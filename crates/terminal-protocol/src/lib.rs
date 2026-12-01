//! Transport types for the browser laboratory terminal.

use serde::{Deserialize, Deserializer, Serialize, de};
use std::{error::Error, fmt};
use uuid::Uuid;

pub const SUBPROTOCOL: &str = "matrix-terminal.v1";
pub const WEBSOCKET_PATH: &str = "/lab-terminal/ws";
pub const MAX_CONTROL_BYTES: usize = 2048;
pub const MAX_INPUT_BYTES: usize = 4096;
pub const MAX_OUTPUT_BYTES: usize = 16384;
pub const MAX_INPUT_FRAME_BYTES: usize = MAX_INPUT_BYTES + 1;
pub const MAX_OUTPUT_FRAME_BYTES: usize = MAX_OUTPUT_BYTES + OUTPUT_HEADER;
pub const MIN_COLUMNS: u16 = 20;
pub const MAX_COLUMNS: u16 = 240;
pub const MIN_ROWS: u16 = 5;
pub const MAX_ROWS: u16 = 80;

const INPUT: u8 = 1;
const OUTPUT: u8 = 2;
const GENERATION_END: usize = 17;
const OUTPUT_HEADER: usize = 25;

#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Ticket(String);

impl Ticket {
    /// Parse the lowercase hexadecimal encoding of 32 random bytes.
    pub fn parse(value: String) -> Result<Self, FrameError> {
        if value.len() != 64
            || !value
                .bytes()
                .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
        {
            return Err(FrameError::InvalidControl);
        }
        Ok(Self(value))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Ticket {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("Ticket([redacted])")
    }
}

impl<'de> Deserialize<'de> for Ticket {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Self::parse(String::deserialize(deserializer)?).map_err(de::Error::custom)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResumeCursor {
    pub terminal_generation: Uuid,
    pub next_output_offset: u64,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ClientControl {
    Authenticate {
        ticket: Ticket,
        resume: Option<ResumeCursor>,
    },
    Resize {
        cols: u16,
        rows: u16,
    },
    Detach {},
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TicketRequest {
    pub csrf: String,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TicketResponse {
    pub ticket: Ticket,
    pub ticket_expires_at: String,
    pub attempt_expires_at: String,
    pub websocket_path: String,
    pub protocol: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CloseReason {
    AuthorizationFailed,
    Unavailable,
    AttemptExpired,
    InvalidFrame,
    ServiceFailure,
    ShellExited,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResetReason {
    OutputUnavailable,
    ShellRestarted,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TerminalState {
    Connected,
    Sealing,
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ServerControl {
    Attached {
        connection_id: Uuid,
        terminal_generation: Uuid,
        attempt_expires_at: String,
    },
    Reset {
        terminal_generation: Uuid,
        reason: ResetReason,
    },
    State {
        state: TerminalState,
    },
    Closed {
        code: CloseReason,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FrameError {
    TooLarge,
    EmptyPayload,
    WrongDirection,
    TruncatedHeader,
    OffsetOverflow,
    InvalidControl,
    InvalidDimensions,
}

impl fmt::Display for FrameError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::TooLarge => "terminal frame exceeds its size limit",
            Self::EmptyPayload => "terminal frame has an empty payload",
            Self::WrongDirection => "unsupported terminal frame type for this direction",
            Self::TruncatedHeader => "terminal frame header is truncated",
            Self::OffsetOverflow => "terminal byte offset exceeds its range",
            Self::InvalidControl => "invalid terminal control frame",
            Self::InvalidDimensions => "terminal dimensions out of range",
        })
    }
}

impl Error for FrameError {}

fn decode_control<T: de::DeserializeOwned>(message: &[u8]) -> Result<T, FrameError> {
    if message.len() > MAX_CONTROL_BYTES {
        return Err(FrameError::TooLarge);
    }
    serde_json::from_slice(message).map_err(|_| FrameError::InvalidControl)
}

pub fn decode_client_control(message: &[u8]) -> Result<ClientControl, FrameError> {
    let control = decode_control(message)?;
    if let ClientControl::Resize { cols, rows } = control
        && (!(MIN_COLUMNS..=MAX_COLUMNS).contains(&cols) || !(MIN_ROWS..=MAX_ROWS).contains(&rows))
    {
        return Err(FrameError::InvalidDimensions);
    }
    Ok(control)
}

pub fn decode_server_control(message: &[u8]) -> Result<ServerControl, FrameError> {
    decode_control(message)
}

fn check_payload(payload: &[u8], maximum: usize) -> Result<(), FrameError> {
    match payload.len() {
        0 => Err(FrameError::EmptyPayload),
        size if size > maximum => Err(FrameError::TooLarge),
        _ => Ok(()),
    }
}

pub fn decode_input(wire: &[u8]) -> Result<&[u8], FrameError> {
    let Some((&INPUT, payload)) = wire.split_first() else {
        return Err(FrameError::WrongDirection);
    };
    check_payload(payload, MAX_INPUT_BYTES)?;
    Ok(payload)
}

pub fn encode_input(payload: &[u8]) -> Result<Vec<u8>, FrameError> {
    check_payload(payload, MAX_INPUT_BYTES)?;
    let mut wire = Vec::with_capacity(1 + payload.len());
    wire.push(INPUT);
    wire.extend_from_slice(payload);
    Ok(wire)
}

/// Borrow terminal bytes. The renderer decides how to interpret them as display data.
pub struct OutputFrame<'a> {
    pub generation: Uuid,
    pub offset: u64,
    pub bytes: &'a [u8],
}

pub fn decode_output(wire: &[u8]) -> Result<OutputFrame<'_>, FrameError> {
    if wire.first() != Some(&OUTPUT) {
        return Err(FrameError::WrongDirection);
    }
    let (header, bytes) = wire
        .split_at_checked(OUTPUT_HEADER)
        .ok_or(FrameError::TruncatedHeader)?;
    check_payload(bytes, MAX_OUTPUT_BYTES)?;
    let generation = Uuid::from_bytes(
        header[1..GENERATION_END]
            .try_into()
            .expect("fixed-size header"),
    );
    let offset = u64::from_be_bytes(
        header[GENERATION_END..]
            .try_into()
            .expect("fixed-size header"),
    );
    check_offset(offset, bytes)?;
    Ok(OutputFrame {
        generation,
        offset,
        bytes,
    })
}

pub fn encode_output(generation: Uuid, offset: u64, bytes: &[u8]) -> Result<Vec<u8>, FrameError> {
    check_payload(bytes, MAX_OUTPUT_BYTES)?;
    check_offset(offset, bytes)?;
    let mut wire = Vec::with_capacity(OUTPUT_HEADER + bytes.len());
    wire.push(OUTPUT);
    wire.extend_from_slice(generation.as_bytes());
    wire.extend_from_slice(&offset.to_be_bytes());
    wire.extend_from_slice(bytes);
    Ok(wire)
}

fn check_offset(offset: u64, payload: &[u8]) -> Result<(), FrameError> {
    offset
        .checked_add(payload.len() as u64)
        .map(|_| ())
        .ok_or(FrameError::OffsetOverflow)
}

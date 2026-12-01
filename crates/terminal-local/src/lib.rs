//! Bounded framing for a gateway and broker communicating over a local stream.

use std::{error::Error, fmt, io};
use terminal_protocol::{MAX_CONTROL_BYTES, MAX_OUTPUT_FRAME_BYTES};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use url::{Host, Url};

#[derive(Clone, PartialEq, Eq)]
pub struct Origin(String);

#[derive(Debug, PartialEq, Eq)]
pub struct InvalidOrigin;

impl fmt::Display for InvalidOrigin {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str("terminal origin must be an exact HTTPS origin")
    }
}

impl Error for InvalidOrigin {}

impl Origin {
    pub fn parse(value: &str, allow_loopback_http: bool) -> Result<Self, InvalidOrigin> {
        let url = Url::parse(value).map_err(|_| InvalidOrigin)?;
        let loopback = match url.host() {
            Some(Host::Domain(host)) => host == "localhost",
            Some(Host::Ipv4(ip)) => ip.is_loopback(),
            Some(Host::Ipv6(ip)) => ip.is_loopback(),
            None => false,
        };
        let allowed_scheme =
            url.scheme() == "https" || (allow_loopback_http && loopback && url.scheme() == "http");
        if !allowed_scheme || url.host().is_none() || url.origin().ascii_serialization() != value {
            return Err(InvalidOrigin);
        }
        Ok(Self(value.to_owned()))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

const TEXT: u8 = 1;
const BINARY: u8 = 2;

#[derive(PartialEq, Eq)]
pub enum Packet {
    Text(Vec<u8>),
    Binary(Vec<u8>),
}

fn valid_length(kind: u8, length: usize) -> io::Result<()> {
    let maximum = match kind {
        TEXT => MAX_CONTROL_BYTES,
        BINARY => MAX_OUTPUT_FRAME_BYTES,
        _ => {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "unknown terminal packet",
            ));
        }
    };
    if length == 0 || length > maximum {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid terminal packet size",
        ));
    }
    Ok(())
}

/// An interrupted read can consume bytes. Close the stream on cancellation.
pub async fn read_packet<R: AsyncRead + Unpin>(reader: &mut R) -> io::Result<Option<Packet>> {
    let mut kind = [0];
    if reader.read(&mut kind).await? == 0 {
        return Ok(None);
    }
    let length = usize::from(reader.read_u16().await?);
    valid_length(kind[0], length)?;
    let mut payload = vec![0; length];
    reader.read_exact(&mut payload).await?;
    Ok(Some(if kind[0] == TEXT {
        Packet::Text(payload)
    } else {
        Packet::Binary(payload)
    }))
}

/// An interrupted write can send a partial packet. Close the stream on cancellation.
pub async fn write_packet<W: AsyncWrite + Unpin>(
    writer: &mut W,
    packet: &Packet,
) -> io::Result<()> {
    let (kind, payload) = match packet {
        Packet::Text(bytes) => (TEXT, bytes),
        Packet::Binary(bytes) => (BINARY, bytes),
    };
    valid_length(kind, payload.len())?;
    let length = u16::try_from(payload.len()).expect("validated packet fits the length field");
    let [high, low] = length.to_be_bytes();
    writer.write_all(&[kind, high, low]).await?;
    writer.write_all(payload).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absolute_canonical_origins_are_required() {
        assert!(Origin::parse("https://study.example.test:8443", false).is_ok());
        for value in [
            "null",
            "https://study.example.test/",
            "https://study.example.test?x=y",
            "https://name@study.example.test",
            "http://study.example.test",
            "http://localhost.evil.test",
        ] {
            assert!(Origin::parse(value, true).is_err());
        }
        assert!(Origin::parse("http://127.0.0.1:8400", false).is_err());
        assert!(Origin::parse("http://127.0.0.1:8400", true).is_ok());
        assert!(Origin::parse("http://[::1]:8400", true).is_ok());
    }

    #[tokio::test]
    async fn packets_round_trip_and_end_cleanly() {
        let control = Packet::Text(b"{}".to_vec());
        let output = Packet::Binary(vec![0xff; MAX_OUTPUT_FRAME_BYTES]);
        let mut wire = Vec::new();
        write_packet(&mut wire, &control).await.unwrap();
        write_packet(&mut wire, &output).await.unwrap();
        let mut source = wire.as_slice();
        assert!(read_packet(&mut source).await.unwrap() == Some(control));
        assert!(read_packet(&mut source).await.unwrap() == Some(output));
        assert!(read_packet(&mut source).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn rejects_over_limit_or_incomplete_packets() {
        let mut oversized = [BINARY, 0xff, 0xff].as_slice();
        assert_eq!(
            read_packet(&mut oversized).await.err().unwrap().kind(),
            io::ErrorKind::InvalidData
        );
        let mut truncated = [TEXT, 0, 2, b'{'].as_slice();
        assert_eq!(
            read_packet(&mut truncated).await.err().unwrap().kind(),
            io::ErrorKind::UnexpectedEof
        );
        let mut output = Vec::new();
        assert!(
            write_packet(&mut output, &Packet::Text(vec![]))
                .await
                .is_err()
        );
        assert!(output.is_empty());
    }
}

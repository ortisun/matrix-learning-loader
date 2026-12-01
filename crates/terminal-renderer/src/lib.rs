//! A bounded, plain-text VT rendering boundary for browser terminals.
//!
//! The renderer accepts untrusted terminal bytes and exposes only a normalized
//! text snapshot and cursor state. It intentionally does not expose VT escape
//! output, HTML, OSC callbacks, hyperlinks, clipboard operations, or terminal
//! initiated resize requests.

use core::fmt;
use core::num::NonZeroU16;

pub use terminal_protocol::{
    MAX_COLUMNS, MAX_OUTPUT_BYTES as MAX_CHUNK_BYTES, MAX_ROWS, MIN_COLUMNS, MIN_ROWS,
};

/// Largest retained scrollback, measured in terminal rows.
pub const MAX_SCROLLBACK_LINES: usize = 4_096;

/// Validated allocation limits for a terminal renderer.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct TerminalConfig {
    rows: u16,
    columns: u16,
    scrollback_lines: usize,
}

impl TerminalConfig {
    /// Validates terminal dimensions and retained scrollback.
    pub fn new(rows: u16, columns: u16, scrollback_lines: usize) -> Result<Self, ConfigError> {
        validate_rows(rows)?;
        validate_columns(columns)?;
        if scrollback_lines > MAX_SCROLLBACK_LINES {
            return Err(ConfigError::ScrollbackOutOfRange {
                value: scrollback_lines,
                max: MAX_SCROLLBACK_LINES,
            });
        }

        Ok(Self {
            rows,
            columns,
            scrollback_lines,
        })
    }

    /// Terminal height in rows.
    pub const fn rows(self) -> u16 {
        self.rows
    }

    /// Terminal width in columns.
    pub const fn columns(self) -> u16 {
        self.columns
    }

    /// Maximum number of retained scrollback rows.
    pub const fn scrollback_lines(self) -> usize {
        self.scrollback_lines
    }
}

impl Default for TerminalConfig {
    fn default() -> Self {
        Self {
            rows: 24,
            columns: 80,
            scrollback_lines: 1_000,
        }
    }
}

/// A rejected terminal configuration.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConfigError {
    /// The requested height was outside the supported range.
    RowsOutOfRange { value: u16, min: u16, max: u16 },
    /// The requested width was outside the supported range.
    ColumnsOutOfRange { value: u16, min: u16, max: u16 },
    /// The requested scrollback exceeded the supported maximum.
    ScrollbackOutOfRange { value: usize, max: usize },
}

impl fmt::Display for ConfigError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::RowsOutOfRange { value, min, max } => {
                write!(formatter, "rows {value} are outside {min}..={max}")
            }
            Self::ColumnsOutOfRange { value, min, max } => {
                write!(formatter, "columns {value} are outside {min}..={max}")
            }
            Self::ScrollbackOutOfRange { value, max } => {
                write!(formatter, "scrollback {value} exceeds {max} lines")
            }
        }
    }
}

impl std::error::Error for ConfigError {}

/// A rejected terminal byte chunk.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum FeedError {
    /// The caller supplied more than [`MAX_CHUNK_BYTES`] at once.
    ChunkTooLarge { actual: usize, max: usize },
}

impl fmt::Display for FeedError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ChunkTooLarge { actual, max } => {
                write!(
                    formatter,
                    "terminal chunk is {actual} bytes; limit is {max}"
                )
            }
        }
    }
}

impl std::error::Error for FeedError {}

/// Cursor state in a [`TextSnapshot`].
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Cursor {
    row: u16,
    column: u16,
    visible: bool,
}

impl Cursor {
    /// Zero-based cursor row.
    pub const fn row(self) -> u16 {
        self.row
    }

    /// Zero-based cursor column.
    pub const fn column(self) -> u16 {
        self.column
    }

    /// Whether the application requested a visible cursor.
    pub const fn is_visible(self) -> bool {
        self.visible
    }
}

/// A plain-text terminal viewport safe to pass to a text-node renderer.
///
/// This type deliberately has no HTML or formatted-terminal serialization.
/// Markup-looking text, such as `<script>`, remains inert text and must be
/// inserted through the UI framework's text-node API rather than `innerHTML`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TextSnapshot {
    text: String,
    cursor: Cursor,
    rows: u16,
    columns: u16,
}

impl TextSnapshot {
    /// Visible viewport contents with VT control sequences removed.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Current cursor state.
    pub const fn cursor(&self) -> Cursor {
        self.cursor
    }

    /// Viewport height.
    pub const fn rows(&self) -> u16 {
        self.rows
    }

    /// Viewport width.
    pub const fn columns(&self) -> u16 {
        self.columns
    }
}

/// A stateful, bounded VT byte-stream renderer.
pub struct TerminalRenderer {
    parser: vt100::Parser,
    config: TerminalConfig,
}

impl TerminalRenderer {
    /// Creates an empty terminal with validated allocation limits.
    pub fn new(config: TerminalConfig) -> Self {
        Self {
            parser: new_parser(config),
            config,
        }
    }

    /// Returns the active validated limits.
    pub const fn config(&self) -> TerminalConfig {
        self.config
    }

    /// Processes one bounded fragment of terminal output.
    ///
    /// UTF-8 code points and VT sequences may span calls. Rejected chunks do
    /// not mutate parser state; callers can split them into smaller fragments.
    pub fn process(&mut self, bytes: &[u8]) -> Result<(), FeedError> {
        if bytes.len() > MAX_CHUNK_BYTES {
            return Err(FeedError::ChunkTooLarge {
                actual: bytes.len(),
                max: MAX_CHUNK_BYTES,
            });
        }
        self.parser.process(bytes);
        Ok(())
    }

    /// Resizes within the same allocation limits while retaining scrollback.
    pub fn resize(&mut self, rows: u16, columns: u16) -> Result<(), ConfigError> {
        validate_rows(rows)?;
        validate_columns(columns)?;

        self.parser.set_size(nonzero(rows), nonzero(columns));
        self.config.rows = rows;
        self.config.columns = columns;
        Ok(())
    }

    /// Returns a normalized plain-text view and cursor state.
    pub fn snapshot(&self) -> TextSnapshot {
        let screen = self.parser.screen();
        let (row, column) = screen.cursor_position();
        let (rows, columns) = screen.size();

        TextSnapshot {
            text: normalize_plain_text(&screen.contents()),
            cursor: Cursor {
                row,
                column,
                visible: !screen.hide_cursor(),
            },
            rows: rows.get(),
            columns: columns.get(),
        }
    }

    /// Number of currently retained scrollback rows.
    pub fn scrollback_len(&self) -> usize {
        self.parser.screen().scrollback_len()
    }

    /// Clears viewport, parser partial state, and scrollback.
    pub fn reset(&mut self) {
        self.parser = new_parser(self.config);
    }
}

impl Default for TerminalRenderer {
    fn default() -> Self {
        Self::new(TerminalConfig::default())
    }
}

fn new_parser(config: TerminalConfig) -> vt100::Parser {
    vt100::Parser::new(
        nonzero(config.rows),
        nonzero(config.columns),
        config.scrollback_lines,
    )
}

fn validate_rows(rows: u16) -> Result<(), ConfigError> {
    if !(MIN_ROWS..=MAX_ROWS).contains(&rows) {
        return Err(ConfigError::RowsOutOfRange {
            value: rows,
            min: MIN_ROWS,
            max: MAX_ROWS,
        });
    }
    Ok(())
}

fn validate_columns(columns: u16) -> Result<(), ConfigError> {
    if !(MIN_COLUMNS..=MAX_COLUMNS).contains(&columns) {
        return Err(ConfigError::ColumnsOutOfRange {
            value: columns,
            min: MIN_COLUMNS,
            max: MAX_COLUMNS,
        });
    }
    Ok(())
}

fn nonzero(value: u16) -> NonZeroU16 {
    NonZeroU16::new(value).expect("validated terminal dimensions are nonzero")
}

fn normalize_plain_text(text: &str) -> String {
    text.chars()
        .map(|character| {
            if character == '\n' {
                '\n'
            } else if character.is_control() || is_bidirectional_control(character) {
                '\u{fffd}'
            } else {
                character
            }
        })
        .collect()
}

fn is_bidirectional_control(character: char) -> bool {
    matches!(
        character,
        '\u{061c}'
            | '\u{200e}'
            | '\u{200f}'
            | '\u{202a}'..='\u{202e}'
            | '\u{2066}'..='\u{2069}'
    )
}

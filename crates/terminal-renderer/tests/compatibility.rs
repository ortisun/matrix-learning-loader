use terminal_renderer::{
    ConfigError, FeedError, MAX_CHUNK_BYTES, MAX_COLUMNS, MAX_ROWS, MAX_SCROLLBACK_LINES,
    MIN_COLUMNS, MIN_ROWS, TerminalConfig, TerminalRenderer,
};

fn renderer(rows: u16, columns: u16, scrollback: usize) -> TerminalRenderer {
    TerminalRenderer::new(TerminalConfig::new(rows, columns, scrollback).unwrap())
}

#[test]
fn configuration_is_bounded_at_the_public_boundary() {
    assert!(TerminalConfig::new(MIN_ROWS, MIN_COLUMNS, 0).is_ok());
    assert!(TerminalConfig::new(MAX_ROWS, MAX_COLUMNS, MAX_SCROLLBACK_LINES).is_ok());

    assert_eq!(
        TerminalConfig::new(MIN_ROWS - 1, MIN_COLUMNS, 0),
        Err(ConfigError::RowsOutOfRange {
            value: MIN_ROWS - 1,
            min: MIN_ROWS,
            max: MAX_ROWS,
        })
    );
    assert!(matches!(
        TerminalConfig::new(MIN_ROWS, MAX_COLUMNS + 1, 0),
        Err(ConfigError::ColumnsOutOfRange { .. })
    ));
    assert!(matches!(
        TerminalConfig::new(MIN_ROWS, MIN_COLUMNS, MAX_SCROLLBACK_LINES + 1),
        Err(ConfigError::ScrollbackOutOfRange { .. })
    ));
}

#[test]
fn oversized_chunks_fail_closed_without_mutating_the_screen() {
    let mut terminal = renderer(5, 20, 0);
    terminal.process(b"before").unwrap();
    let before = terminal.snapshot();

    assert_eq!(
        terminal.process(&vec![b'x'; MAX_CHUNK_BYTES + 1]),
        Err(FeedError::ChunkTooLarge {
            actual: MAX_CHUNK_BYTES + 1,
            max: MAX_CHUNK_BYTES,
        })
    );
    assert_eq!(terminal.snapshot(), before);
}

#[test]
fn fragmented_utf8_and_escape_sequences_match_a_single_chunk() {
    let bytes = "olá 🦀\u{1b}[2;4Hfim".as_bytes();
    let mut complete = renderer(5, 20, 8);
    complete.process(bytes).unwrap();

    let mut fragmented = renderer(5, 20, 8);
    for byte in bytes {
        fragmented.process(core::slice::from_ref(byte)).unwrap();
    }

    assert_eq!(fragmented.snapshot(), complete.snapshot());
    assert!(fragmented.snapshot().text().contains("olá 🦀"));
    assert!(fragmented.snapshot().text().contains("fim"));
}

#[test]
fn standard_cursor_erase_and_visibility_controls_are_rendered() {
    let mut terminal = renderer(5, 20, 0);
    terminal.process(b"abc\x08Z\r\n12345\x1b[2DZ").unwrap();
    assert_eq!(terminal.snapshot().text(), "abZ\n123Z5");

    terminal.process(b"\x1b[2J\x1b[2;3Hok\x1b[?25l").unwrap();
    let snapshot = terminal.snapshot();
    assert_eq!(snapshot.text(), "\n  ok");
    assert_eq!(
        (snapshot.cursor().row(), snapshot.cursor().column()),
        (1, 4)
    );
    assert!(!snapshot.cursor().is_visible());

    terminal.process(b"\x1b[?25h").unwrap();
    assert!(terminal.snapshot().cursor().is_visible());
}

#[test]
fn osc_metadata_has_no_clipboard_link_title_or_resize_side_channel() {
    let mut terminal = renderer(5, 20, 0);
    terminal
        .process(
            b"\x1b]2;owned title\x07\
              \x1b]52;c;c2VjcmV0\x07\
              \x1b]8;;https://example.invalid/\x07label\
              \x1b]8;;\x07\
              \x1b[8;80;240t",
        )
        .unwrap();

    let snapshot = terminal.snapshot();
    assert_eq!(snapshot.text(), "label");
    assert_eq!((snapshot.rows(), snapshot.columns()), (5, 20));
    assert!(!snapshot.text().contains("secret"));
    assert!(!snapshot.text().contains("example.invalid"));
    assert!(!snapshot.text().contains("owned title"));
}

#[test]
fn snapshot_is_plain_normalized_text_not_terminal_or_html_markup() {
    let mut terminal = renderer(5, 40, 0);
    terminal
        .process(b"\x1b[31m<script>alert(1)</script>\x1b[0m")
        .unwrap();

    let snapshot = terminal.snapshot();
    assert_eq!(snapshot.text(), "<script>alert(1)</script>");
    assert!(
        snapshot
            .text()
            .chars()
            .all(|character| character == '\n' || !character.is_control())
    );
}

#[test]
fn scrollback_and_repeated_resize_stay_within_configured_limits() {
    let mut terminal = renderer(MIN_ROWS, MIN_COLUMNS, 3);
    for line in 0..100 {
        terminal
            .process(format!("line {line}\r\n").as_bytes())
            .unwrap();
    }
    assert!(terminal.scrollback_len() <= 3);

    for step in 0..500 {
        let rows = MIN_ROWS + (step % (MAX_ROWS - MIN_ROWS + 1));
        let columns = MIN_COLUMNS + (step % (MAX_COLUMNS - MIN_COLUMNS + 1));
        terminal.resize(rows, columns).unwrap();
        assert_eq!(
            (terminal.snapshot().rows(), terminal.snapshot().columns()),
            (rows, columns)
        );
        assert!(terminal.scrollback_len() <= 3);
    }
}

#[test]
fn unterminated_oversized_osc_recovers_after_a_terminator() {
    let mut terminal = renderer(5, 20, 0);
    terminal.process(b"\x1b]52;c;").unwrap();
    for _ in 0..128 {
        terminal.process(&[b'A'; MAX_CHUNK_BYTES]).unwrap();
    }
    terminal.process(b"\x07ready").unwrap();

    assert_eq!(terminal.snapshot().text(), "ready");
}

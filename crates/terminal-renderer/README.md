# Terminal renderer compatibility spike

This workspace crate evaluates `vt100` as the Rust/WASM parser for the lab terminal. It exports a bounded text snapshot and shares the transport limits with `terminal-protocol`.

## Decision

The spike pins `vt100` 0.18.1 (MIT, Rust 1.85) and disables its default `std`
feature. This distinction is security-relevant: `vt100` delegates parsing to
`vte` 0.15.0. With `std`, VTE stores a pending Operating System Command (OSC)
in a growable `Vec`; without it, VTE uses a fixed `ArrayVec` whose default OSC
capacity is 1,024 bytes. VTE also fixes CSI parameters at 32 entries,
intermediates at two bytes, OSC parameters at 16 entries, and incomplete UTF-8
at four bytes.

The wrapper adds application bounds:

- 5–80 rows and 20–240 columns;
- 0–4,096 retained scrollback rows;
- at most 16 KiB per `process` call, rejected before parser mutation;
- no callback object, so bell, title, terminal resize, OSC 52 clipboard, and
  unhandled OSC requests are inert;
- only normalized plain text plus cursor state is exposed. Formatted VT output,
  hyperlinks, HTML serialization, and callback metadata are not exposed.

The UI adapter must render `TextSnapshot::text()` through a framework text node
or equivalent `textContent` operation. It must not place the string in
`innerHTML`. Markup-looking terminal output is preserved as visible, inert text.

## Verified compatibility

The tests cover fragmented UTF-8 and escape input, cursor addressing, carriage
return, erase-display, cursor visibility, bounded scrollback, repeated resize,
and recovery after a multi-megabyte unterminated OSC sequence. They also verify
that title, hyperlink, clipboard, and terminal-initiated resize sequences have
no observable side channel through this API.

Run native tests and the actual WASM compilation with:

```sh
cargo test -p terminal-renderer --locked
cargo check -p terminal-renderer \
  --target wasm32-unknown-unknown --locked
cargo tree -p terminal-renderer \
  -e features --locked
```

## Explicit limitations

- This is a text-and-cursor renderer, not a complete browser terminal widget.
  It does not yet export cell colors or attributes, keyboard input encoding,
  selection, accessibility roles, or a canvas/DOM layout adapter.
- `vt100::Parser::set_size` truncates or extends rows rather than reflowing them;
  its upstream documentation identifies this as unlike most terminals.
- The configured scrollback bounds retained rows, but not their byte size with a
  single fixed constant. Cell storage is nevertheless bounded by the validated
  maximum width, height, scrollback row count, and vt100's fixed per-cell text
  representation.
- CPU consumption is proportional to accepted bytes. The 16 KiB call limit is a
  scheduling boundary, not a lifetime byte quota; the transport still needs
  rate limiting and the architecture's absolute 256 KiB replay cap.
- The no-`std` VTE OSC buffer silently truncates commands past 1,024 bytes. This
  is the desired fail-closed behavior here because all OSC callbacks are inert.
- Full-screen programs and exact terminal resize reflow remain out of scope for
  the first `/bin/sh` lab terminal milestone.

## Primary sources

- [`vt100` 0.18.1 API](https://docs.rs/vt100/0.18.1/vt100/)
- [`vt100` parser source](https://github.com/doy/vt100-rust/blob/v0.18.1/src/parser.rs)
- [`vt100` callback contract](https://github.com/doy/vt100-rust/blob/v0.18.1/src/callbacks.rs)
- [`vte` 0.15.0 parser bounds](https://github.com/alacritty/vte/blob/v0.15.0/src/lib.rs)
- [`vte` 0.15.0 fixed parameter storage](https://github.com/alacritty/vte/blob/v0.15.0/src/params.rs)
- [`vt100` 0.18.1 crate metadata](https://crates.io/crates/vt100/0.18.1)

# poshanka-gui-ui

poshanka's look: notification cards measured and painted into BGRA frames, and stacks of
them composed into one image, from plain values (a `CardStyle` and a `Card`). It knows
neither the provider nor Wayland.

May depend on: no workspace crate; restricted libraries: `parley`, `resvg`, `vello_cpu`
([crates/README.md](../README.md)).

Features: `icons` (PNG and SVG icons, raw icon pixels; without it a card shows a square in
the icon's place).

| Module | What |
| ------ | ---- |
| `tokens` | Colors (`#RRGGBB[AA]` to BGRA); text alignment, icon position, progress mode |
| `atoms::text` | Fonts, the markup parser, text laid out, wrapped and cut with an ellipsis |
| `atoms::icon` | Where an icon comes from; with `icons`, finding and decoding it |
| `atoms::shape` | Rounded rectangles |
| `molecules::card` | `CardStyle`, `Card`; the templates filled in, the card measured and painted (at any scale: `paint_computed_at`) |
| `molecules::stack` | Cards composed into one image at a scale (`compose_stack_at`), with where each one landed in logical pixels |
| `error` | Why a card could not be drawn |

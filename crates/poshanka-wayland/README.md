# poshanka-wayland

poshanka's overlay on Wayland: a `zwlr_layer_shell_v1` surface per output (or only the
named one) showing one image, the stack of cards, anchored to a corner; pointer clicks and
touches on it as plain events with their position. It knows nothing of notifications or of
how the image was drawn.

May depend on: no workspace crate; restricted libraries: `wayland-client`,
`wayland-protocols-wlr` ([docs/CRATES.md](../../docs/CRATES.md)).

| Item | What |
| ---- | ---- |
| `Overlay` | `connect`, `show` an image (kept, and put on outputs as they appear), `hide`, `wait` for the compositor or other descriptors, `events`, `close` |
| `OverlaySpec`, `Corner` | Where it goes: the corner, the side margin, the layer, the output |
| `Event`, `Button` | A click (released button) or a touch, at a position in the image |
| `Image` | Premultiplied ARGB8888 pixels, BGRA in memory |
| `OverlayError` | Why it failed |

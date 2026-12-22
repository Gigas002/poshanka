# poshanka-wayland

poshanka's overlay on Wayland, on smithay-client-toolkit: a `zwlr_layer_shell_v1` surface
per output (or only the
named one) showing one image, the stack of cards, anchored to a corner; pointer clicks and
touches on it as plain events with their position. It knows nothing of notifications or of
how the image was drawn.

May depend on: no workspace crate; restricted libraries: `smithay-client-toolkit`,
`wayland-client`, `wayland-protocols` ([crates/README.md](../README.md)).

| Item | What |
| ---- | ---- |
| `Overlay` | `connect`, `show` a scene (kept, and put on outputs as they appear), the `scales` to draw it at, whether a surface was `rescaled`, `hide`, `wait` for the compositor or other descriptors, `events`, `close` |
| `Scene`, `Scale` | The image at each scale (HiDPI: `wp_fractional_scale_v1` with `wp_viewporter`, or an integer buffer scale), and its logical size |
| `OverlaySpec`, `Corner` | Where it goes: the corner, the side margin, the layer, the output |
| `Event`, `Button` | A click (released button) or a touch, at a logical position in the image |
| `Image` | Premultiplied ARGB8888 pixels, BGRA in memory |
| `OverlayError` | Why it failed |

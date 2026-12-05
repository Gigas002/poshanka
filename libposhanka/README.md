# libposhanka

Notifications as a provider (notred) sends them, and the provider itself: its feed script's
lines, the first `list`, and the commands a click or a tap sends. No config files, no
command line.

May depend on: no workspace crate; restricted libraries: `serde_json`
([docs/CRATES.md](../docs/CRATES.md)). Until steps 1.3 and 1.4 of
[docs/PLAN.md](../docs/PLAN.md), it also holds the renderer and the Wayland overlay.

Features: `icons` (PNG and SVG icons, raw icon pixels).

| Module | What |
| ------ | ---- |
| `model` | Notifications, a card's style, the stack's placement |
| `feed` | The feed script, `list`, `close`, `activate`, `input` |
| `error` | What can go wrong at run time |
| `color`, `icon`, `render` | Colors, icons, cards measured and painted (moving to `poshanka-gui-ui`) |
| `wayland`, `subscriber` | The overlay and its loop, the start-up (moving to `poshanka-wayland` and `poshanka`) |

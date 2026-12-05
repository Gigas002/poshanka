# libposhanka

Notifications as a provider (notred) sends them, and the provider itself: its feed script's
lines, the first `list`, and the commands a click or a tap sends. No config files, no
command line, no drawing.

May depend on: no workspace crate; restricted libraries: `serde_json`
([docs/CRATES.md](../docs/CRATES.md)). Until step 1.4 of [docs/PLAN.md](../docs/PLAN.md), it
also holds the Wayland overlay, which paints with `poshanka-gui-ui`.

Features: `icons` (`poshanka-gui-ui`'s, for the overlay).

| Module | What |
| ------ | ---- |
| `model` | Notifications, the stack's placement |
| `feed` | The feed script, `list`, `close`, `activate`, `input` |
| `error` | What can go wrong at run time |
| `wayland`, `subscriber` | The overlay and its loop, the start-up (moving to `poshanka-wayland` and `poshanka`) |

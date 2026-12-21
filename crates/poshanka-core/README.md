# poshanka-core

Notifications as a provider (notred) sends them, and the provider itself: its feed script's
lines, the first `list`, and the commands a click or a tap sends. No config files, no
command line, no drawing.

May depend on: no workspace crate; restricted libraries: `serde_json`
([docs/CRATES.md](../../docs/CRATES.md)).

| Module | What |
| ------ | ---- |
| `model` | Notifications, the stack's placement |
| `feed` | The feed script, `list`, `close`, `activate`, `input` |

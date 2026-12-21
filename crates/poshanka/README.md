# poshanka

The binary: it reads `config.toml`, the theme and its override fragments, and runs the card
stack until `SIGTERM` or `SIGINT`.

May depend on: `poshanka-core`, `poshanka-gui-ui`, `poshanka-wayland`; restricted libraries:
`clap`, `toml`, `tracing-subscriber` ([docs/CRATES.md](../../docs/CRATES.md)).

Features: `icons` (default: PNG and SVG icons and raw icon pixels, `poshanka-gui-ui`'s).

| Module | What |
| ------ | ---- |
| `cli`, `settings` | The flags; the settings resolved from the config and the theme |
| `config`, `theme` | `config.toml`; the theme and its override fragments |
| `ui` | The loop over its ports (`Display`, `Feed`, `Provider`, `StyleSource`) |
| `screens::stack` | The stack: state (notifications, where each card landed, what a gesture asks), `view_model` (each card's style and content), `view` (cards painted and composed) |
| `widgets::card` | A card painted |
| `app` | Start-up: the first `list`, the feed thread, the overlay; `ports`: the real ports; `style`: each notification's style, read again on reload |
| `signals` | `SIGTERM` and `SIGINT` as a descriptor the loop polls |
| `logger`, `error` | Logging; the config's and the overlay's errors |

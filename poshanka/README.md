# poshanka

The binary: it reads `config.toml`, the theme and its override fragments, and runs the card
stack until `SIGTERM` or `SIGINT`.

May depend on: `libposhanka`, `poshanka-gui-ui`, `poshanka-wayland`; restricted libraries:
`clap`, `toml`, `tracing-subscriber` ([docs/CRATES.md](../docs/CRATES.md)).

Features: `icons` (default: PNG and SVG icons and raw icon pixels, `poshanka-gui-ui`'s).

| Module | What |
| ------ | ---- |
| `cli`, `settings` | The flags; the settings resolved from the config and the theme |
| `config`, `theme` | `config.toml`; the theme and its override fragments |
| `app` | Starting the stack; `stack`: the loop (the feed, cards painted and shown, clicks sent to the provider); `style`: each notification's style, read again on reload |
| `signals` | `SIGTERM` and `SIGINT` as a descriptor the loop polls |
| `logger`, `error` | Logging; the config's and the overlay's errors |

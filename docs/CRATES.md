# The crates

Every crate of poshanka, what it may depend on and what it owns. **This structure is a
rule**: a change to it needs a reason, the user's agreement, and lands here first. The
template's `scripts/check_crates.py` (the `crates` gate) checks every manifest against the
table and the diagram below. The layers and why they exist are in
[ARCHITECTURE.md](ARCHITECTURE.md) §1 and §14; what the code doesn't follow yet is in its
§0, "Migration pending".

The crates sit at the repository root, each in the folder of its name (planned ones
included), not in `crates/`.

## The graph

Arrows point from a crate to what it may depend on. Dependencies point down only.

```mermaid
flowchart TD
    subgraph l0 [Frontends: binaries]
        poshanka[poshanka]
    end
    subgraph l1 [Design system: no domain logic]
        poshanka_gui_ui[poshanka-gui-ui: planned]
    end
    subgraph l2 [Platform: the Wayland connection]
        poshanka_wayland[poshanka-wayland: planned]
    end
    subgraph l3 [Domain and use cases]
        libposhanka[libposhanka]
    end

    poshanka --> libposhanka
    poshanka --> poshanka_wayland
    poshanka --> poshanka_gui_ui
```

## The rules

<!-- crates:begin -->
| Crate | Depends on | Tests also use | Restricted dependencies |
| ----- | ---------- | -------------- | ----------------------- |
| `libposhanka` |  |  | `serde_json` |
| `poshanka-wayland` |  |  | `wayland-client`, `wayland-protocols-wlr` |
| `poshanka-gui-ui` |  |  | `parley`, `resvg`, `vello_cpu` |
| `poshanka` | `libposhanka`, `poshanka-gui-ui`, `poshanka-wayland` | `wayland-client`, `wayland-protocols-wlr` | `clap`, `toml`, `tracing-subscriber` |
<!-- crates:end -->

- **Depends on**: the workspace crates a crate may use; **Tests also use**: the workspace
  crates and restricted libraries its tests may add (`[dev-dependencies]`: a live test
  driving a compositor or a bus). Anything else is an error.
- **Restricted dependencies** are the libraries that decide a terminal, a toolkit, a
  display protocol, a command line, a file format or a backend. Each may appear only in the
  crates that list it; every other library is free to use by the rules of ARCHITECTURE.md
  §10. The restricted libraries:
  <!-- restricted:begin -->
  `clap`, `crossterm`, `dirs`, `parley`, `ratatui`, `resvg`, `serde_json`, `toml`, `tracing-subscriber`, `vello_cpu`, `wayland-client`, `wayland-protocols-wlr`
  <!-- restricted:end -->
- A table lists what is **allowed**, not what is used: an edge can be added here before
  its first use.

## Who owns what

| Crate | Layer | Owns | Never |
| ----- | ----- | ---- | ----- |
| `libposhanka` | Domain and use cases | The popup model and the provider feed (notifications from notred); headless | Wayland, drawing |
| `poshanka-wayland` (planned) | Platform (Wayland) | The Wayland connection: layer-shell surfaces, buffers, outputs, pointer input as plain events (today `libposhanka/src/wayland`, `subscriber/`) | the popup model, the look |
| `poshanka-gui-ui` (planned) | Design system | The look: tokens, atoms and molecules (text, icons, a card) drawn on a canvas it is given (today `libposhanka/src/render`, `icon/`, `color/`) | domain types, the Wayland connection |
| `poshanka` | Frontend | The binary: cli, config, settings, logger, signals, the loop, the popups' screen (state, view model, view) and card widgets | the popup rules, protocol code |

**Headless first**: everything poshanka does runs without a UI, so every frontend and the
tests share it and behave the same; a frontend only reads input and draws.

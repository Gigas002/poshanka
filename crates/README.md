# The crates

Every crate of poshanka, what it may depend on and what it owns. **This structure is a
rule**: a change to it needs a reason, the user's agreement, and lands here first. The
template's `scripts/check_crates.py` (the `crates` gate) checks every manifest against the
table and the diagram below. The layers and why they exist are in
[ARCHITECTURE.md](../docs/ARCHITECTURE.md) §1 and §14; how they map onto this repository,
its §0.

The crates sit in `crates/`, each in the folder of its name.

## The graph

Arrows point from a crate to what it may depend on. Dependencies point down only.

```mermaid
flowchart TD
    subgraph l0 [Frontends: binaries]
        poshanka[poshanka]
    end
    subgraph l1 [Design system: no domain logic]
        poshanka_gui_ui[poshanka-gui-ui]
    end
    subgraph l2 [Platform: the Wayland connection]
        poshanka_wayland[poshanka-wayland]
    end
    subgraph l3 [Domain and use cases]
        poshanka_core[poshanka-core]
    end

    poshanka --> poshanka_core
    poshanka --> poshanka_wayland
    poshanka --> poshanka_gui_ui
```

## The rules

<!-- crates:begin -->
| Crate | Depends on | Tests also use | Restricted dependencies |
| ----- | ---------- | -------------- | ----------------------- |
| `poshanka-core` |  |  | `serde_json` |
| `poshanka-wayland` |  |  | `smithay-client-toolkit`, `wayland-client`, `wayland-protocols` |
| `poshanka-gui-ui` |  |  | `parley`, `resvg`, `vello_cpu` |
| `poshanka` | `poshanka-core`, `poshanka-gui-ui`, `poshanka-wayland` | `wayland-client`, `wayland-protocols-wlr` | `clap`, `toml`, `tracing-subscriber` |
<!-- crates:end -->

- **Depends on**: the workspace crates a crate may use; **Tests also use**: the workspace
  crates and restricted libraries its tests may add (`[dev-dependencies]`: a live test
  driving a compositor or a bus). Anything else is an error.
- **Restricted dependencies** are the libraries that decide a terminal, a toolkit, a
  display protocol, a command line, a file format or a backend. Each may appear only in the
  crates that list it; every other library is free to use by the rules of ARCHITECTURE.md
  §10. The restricted libraries:
  <!-- restricted:begin -->
  `clap`, `crossterm`, `dirs`, `parley`, `ratatui`, `resvg`, `serde_json`, `smithay-client-toolkit`, `toml`, `tracing-subscriber`, `vello_cpu`, `wayland-client`, `wayland-protocols`, `wayland-protocols-wlr`
  <!-- restricted:end -->
- A table lists what is **allowed**, not what is used: an edge can be added here before
  its first use.

## Who owns what

| Crate | Layer | Owns | Never |
| ----- | ----- | ---- | ----- |
| `poshanka-core` | Domain and use cases | The popup model and the provider feed (notifications from notred); headless | Wayland, drawing |
| `poshanka-wayland` | Platform (Wayland) | The Wayland connection: a layer-shell surface per output (or the named one) showing one image at each surface's scale, its buffers and size handshake, clicks and touches as plain events | the popup model, the look |
| `poshanka-gui-ui` | Design system | The look, from plain values: colors and the style's choices, text and markup, icons, shapes, a card measured and painted, a stack of cards composed | domain types, the Wayland connection |
| `poshanka` | Frontend | The binary: cli, config, settings, logger, signals, the loop, the popups' screen (state, view model, view) and card widgets | the popup rules, protocol code |

**Headless first**: everything poshanka does runs without a UI, so every frontend and the
tests share it and behave the same; a frontend only reads input and draws.

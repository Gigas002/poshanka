# Plan: poshanka

## Goal

Bring poshanka onto the layered architecture of [ARCHITECTURE.md](ARCHITECTURE.md) (§0,
"Migration pending") without changing anything a user sees: the same cards pixel for
pixel, the same stack on every output and corner, the same clicks and taps sent to the
provider, the same config, theme, flags and exit codes. Done when §0 lists no pending item
and `scripts/gates.sh`, with the `crates` gate, passes.

## Decisions

Asked (the user, 2026-12-05, QA selector): the full migration, not boundaries only;
dependencies to their latest versions, majors included; dependabot groups all updates
into one pull request.

Chosen (details in [DECISIONS.md](DECISIONS.md)):

- `poshanka-gui-ui` draws from plain values: a card's style (`CardStyle`, with its
  alignment, icon position and progress mode) and its content (`Card`: id, app, summary,
  body, markup or not, icon, progress). It owns the renderer (text, markup, measuring,
  painting), the icons (lookup and decoding, the `icons` feature), the colors, and the
  stack: cards composed into one image, with where each one landed.
- `poshanka-wayland` owns the connection: an overlay surface per output (or the named
  one), its size and buffers, and pointer clicks and touches as plain events with their
  position. It knows nothing of notifications.
- libposhanka keeps the domain: the notification model and the provider feed.
- poshanka's loop takes its ports: the overlay, the feed, the stop signal and the
  provider's commands. Its one screen, the stack, holds the notifications and where each
  card is; a click or a tap becomes a provider command. The `StyleSource` trait and the
  start-up (`subscriber`) move into poshanka.

## Interface

Unchanged: [README.md](../README.md), the config and theme (`examples/`). Logs keep their
messages; their targets name the new crates (`poshanka_wayland`, `poshanka_gui_ui`).

## Architecture

| Crate | Module | Responsibility |
| ----- | ------ | -------------- |
| libposhanka | `model/`, `feed/`, `error` | Notifications as the provider sends them; the feed script, `list` and the provider's commands |
| poshanka-gui-ui | `tokens/` | Colors (`#RRGGBB[AA]` to BGRA) and the card's style |
| poshanka-gui-ui | `atoms/` | Text (fonts, markup, layout), icons, shapes |
| poshanka-gui-ui | `molecules/` | A card, measured and painted; the stack of cards composed |
| poshanka-wayland | `lib` | The overlay: outputs, layer surfaces, buffers, configure handshake; pointer and touch events |
| poshanka | `ui/` | The loop over its ports |
| poshanka | `screens/stack/` | State (notifications, card extents); `view_model/` (style and content per card); `view/` (the composed image) |
| poshanka | `app/` | Start-up, the style source (theme and overrides), the real ports |

**Crate rules**: [CRATES.md](../crates/README.md) as agreed; no change.

**Screens**: one, the stack.

## Risks and unknowns

| Risk | Check | Decides |
| ---- | ----- | ------- |
| The renderer's move changes a card | 43 cards (alignments × icon positions, markup, wrapping, scripts, progress, fonts, borders, icons) measured and painted, before and after | Nothing ships until identical |
| The loop's move changes the stack, its placement or clicks | poshanka in a headless sway: 4 corners, stacks of 4, 2, 1 and none, whole-screen screenshots, and the provider calls a right and a left click make, before and after; the 13 live tests | Same |

## Milestones and steps

### 1. The layered architecture

- [x] 1.1 Dependencies updated (parley 0.14), dependabot grouped (31229a7, 46c516c).
- [x] 1.2 Workspace lints; public items documented; module folders; crate READMEs.
- [x] 1.3 `poshanka-gui-ui`: the renderer, icons, colors and the stack's composition, on
      plain values. Done when the 43 cards are identical.
- [x] 1.4 `poshanka-wayland`: the overlay and its events; the loop and the start-up move
      to poshanka (libposhanka may depend on neither). Done when the live screens and
      calls are identical.
- [x] 1.5 poshanka: the loop with its ports, `screens/stack` as state + view model + view,
      the start-up. Done when the live screens and calls are identical.
- [x] 1.6 The template's scripts and the `crates` gate in CI; AGENTS.md's commands; §0's
      Migration pending emptied.

## Progress

- 1.1 31229a7: parley 0.13 to 0.14; 42 of the 43 cards identical; the right-to-left
  card's Hebrew words sit closer (46c516c corrects its description).
- 1.2: lints in the workspace, `unsafe` denied and allowed at its three places (DECISIONS);
  libposhanka's public items documented (144); `feed`'s modules, both `error`s and
  poshanka's `app/style` (with the style tests from `app/tests.rs`) in folders, with tests
  for the provider spec and the errors; READMEs for both crates.
- 1.3: `poshanka-gui-ui` holds the renderer, icons, colors and the stack's composition,
  drawing from its own `CardStyle` and `Card`; libposhanka's overlay turns a notification
  into a card and paints with it until 1.4. The 43 cards are identical (layouts and
  pixels), so are the live screens and calls in headless sway. The render tests sit with
  their modules (markup, text, template, measure, paint, stack); new ones for shapes, the
  error and a template with links.
- 1.4: `poshanka-wayland` holds the overlay (outputs, layer surfaces, buffers, the size
  handshake, clicks and touches as events); the loop, `StyleSource` and the start-up
  moved, as they were, to `poshanka/src/app/stack`; libposhanka keeps the model and the
  provider. The live screens and calls are identical (twice); so are both outputs'
  pixels and the paint count when an output is created while cards are shown.
- 1.5: the loop in `ui/` over four ports; `screens/stack` (state, view model, view),
  `widgets/card`, `app/` (start-up, the real ports), fakes in `testing.rs`; 20 new tests
  (84 in all). The live screens and calls, the new output's pixels and paints, and the
  start-up failures (no compositor, a missing config, a broken theme, a bad flag: output
  and exit codes) are the same as before the refactor, but for the log target.
- 1.6: the template's scripts; CI's `crates` job; release builds stripped. `stress.sh 20`:
  6 binaries (the live tests too), 0 failures. The release build's live screens and
  calls are identical to the ones before the refactor.

# Decisions

Why poshanka is the way it is. One entry per decision: dependencies above all
(ARCHITECTURE.md §10.2), but also layouts, formats and trade-offs a newcomer would
question. Newest last. When a decision is reversed, add a new entry and point the old one
to it; don't delete history.

Format:

```markdown
## <YYYY-MM-DD> <short title>

**Decision**: <what>. **Why**: <the reason, the constraint>. **Alternatives**: <what else
was considered, and why not>. **Cost**: <weight, binary size, lock-in>, if any.
```

---

## 2026-12-05 The target architecture, from the rust template

### Layers and crate rules

**Decision** (the user, through the QA selector): poshanka follows the rust template's
layers (ARCHITECTURE.md §1.1): `libposhanka` holds the domain and the use cases together
(one frontend shares them, so a separate use-case crate would add nothing yet); the look
is the design system `poshanka-gui-ui`; the Wayland connection is the platform crate
`poshanka-wayland`. The crate rules are [CRATES.md](../crates/README.md), checked by the template's
`scripts/check_crates.py`; the crates stay at the repository root and keep their names.
**Why**: the frontends only read input and draw, so behaviour is the same everywhere and
tested without a UI; the compiler enforces the boundaries. **Alternatives**: moving every
crate into `crates/` (path churn for CI and packaging), a use-case crate in every
repository (busywork for one frontend). **Cost**: the refactor in ARCHITECTURE.md §0.

### UI: design system, screens as state + view model + view

**Decision** (the user): the UI's look lives in its own design system crate (tokens, atoms,
molecules; plain values, no domain), and each screen is state, a pure view model and a pure
view; widgets are props and render (ARCHITECTURE.md §4.1). **Why**: what a screen says is
tested without a terminal, its layout from a view model built by hand; the look is set in
one place. **Alternatives**: a design-system module inside the frontend (nothing stops
domain types leaking in), draw functions reading state directly (every test through the
screen).

### The Wayland connection in a platform crate

**Decision** (the user): the Wayland connection, surfaces, buffers, outputs and input are
`poshanka-wayland`, a library of their own: neither in the headless `libposhanka` nor in the binary
(ARCHITECTURE.md §4.1). **Why**: the domain stays testable without a compositor, and the
protocol plumbing, the look and the screens change and are tested apart. **Alternatives**:
Wayland in the library (not headless), or in the binary (protocol, look and screens mixed).

### Fakes at ports, no mock library

**Decision**: what tests can't use for real (time, input, a terminal, a service) sits behind
a port with a hand-written fake (ARCHITECTURE.md §7.7). **Why**: mocks pin how code works
inside and break on every refactor; fakes are asserted on results.

### Questions through the QA selector, up front

**Decision** (the user): agents ask every open question before a job, in the question
selector, each option with its pros and cons, the recommended one first (AGENTS.md rule
9); a point enters the docs only once agreed there (rule 12). **Why**: the user decides
what matters once, with the trade-offs in view, instead of finding a guess in the code.

### Dependabot: one grouped pull request

**Decision** (the user): dependabot groups every Cargo update, majors included, into one
weekly pull request, and every GitHub Actions update into another. **Why**: one pull
request a week to review, and the lockfile moves as a whole. **Alternatives**: majors in
pull requests of their own (more pull requests). **Cost**: a major that breaks the build
holds the whole group until it's fixed in that pull request.

## 2026-12-06 The migration

### Workspace lints; `unsafe` denied, not forbidden

**Decision**: the workspace warns on `missing_docs` and denies `unsafe_code`; the three
places that need it allow it with their safety argument: the feed script's
`pre_exec` (the kernel ends the script with poshanka), the signal handler's `write(2)`, and
installing it (`pipe2`, `sigaction`); its test raises the signal with `raise(3)`. **Why**:
one place for the lints every crate follows; `forbid` cannot be lifted where the platform
needs it, and those calls have no safe form in std. **Alternatives**: the `signal-hook`
crate (a dependency for two calls); sending the signal to the process instead of `raise`
in the test (another thread may take it after the test reads: it failed).

### poshanka-gui-ui draws from plain values

**Decision**: the design system draws a card from a `CardStyle` and a `Card` (id, app,
summary, body, markup or not, icon, progress, desktop entry), its own types, not
libposhanka's `NotificationView`; it also owns the icons (found in the XDG themes and
decoded: `resvg` is its library) and the stack's composition. `TextAlign`, `IconPos` and
`ProgressMode` are its tokens; `IconRef` and `RawIconData` exist in both crates, and the
frontend copies one into the other. Until the overlay leaves libposhanka (step 1.4),
libposhanka depends on it to paint. **Why**: CRATES.md gives the design system no
workspace dependency, so it cannot name a notification; the frontend's view model turns a
notification into a card. **Alternatives**: the design system depends on libposhanka (the
look would follow the domain's types; the rules forbid it).

### poshanka-wayland shows an image; the loop moves to poshanka

**Decision**: the platform crate's `Overlay` shows one image (the composed stack) on every
eligible output, keeps it, and puts it on outputs that appear or get their name later; it
reports released pointer buttons and touches as events with their position. The loop
that painted cards in libposhanka moved to poshanka (`app/stack`) in the same step, with
`StyleSource` and the start-up, since libposhanka may depend on neither new crate; it
asks the overlay to `wait` on its own descriptors (the stop pipe, the feed's wakeup).
libposhanka keeps the model and the provider and loses `PoshankaError`. **Why**:
CRATES.md: the platform crate knows nothing of notifications, and the domain nothing of
Wayland. A new output used to have every card painted again; it now gets the kept image,
the same pixels (checked with an output created in a headless sway). **Alternatives**:
the overlay calls back into the frontend to paint (a callback per output for one image).

### poshanka's loop takes four ports

**Decision**: the loop runs on a `Display` (show, hide, and `wait` for what woke it: the
stop signal, gestures, or the feed), a `Feed` (the signals since last time), a `Provider`
(an action sent without waiting) and the `StyleSource`. The stack screen holds the
notifications and the cards' extents and turns a gesture into a `ProviderAction`; the
view model builds each card's style and content, and the view paints, reverses for
bottom corners, and composes. The real `Display` waits on the overlay together with the
stop pipe and the feed's wakeup socket. **Why**: the loop, the screen and the view are
tested with fakes (ARCHITECTURE.md §7.7), without a compositor or a provider; the live
tests still cover the real ports. **Alternatives**: the overlay's events and descriptors
passed to the loop directly (the loop then needs Wayland to be tested).

## 2026-12-21 Quick gate per commit, all gates before a push

**Decision**: every commit passes `scripts/gates.sh quick` (formatting, clippy and tests at
the default level); the full `scripts/gates.sh` runs once, before a push and before an
agent reports a job done (AGENTS.md rule 1, ARCHITECTURE.md §11). **Why**: the full run
builds clippy and the tests three times, too slow for small commits; the quick gate still
keeps each commit building and passing its tests, so commits can be cherry-picked and
bisected. **Alternatives**: the full gates on every commit (slow, and it pushes towards
bigger commits); only `cargo check` and fmt per commit (a commit with a failing test can
land). **Cost**: a failure at another feature level, in the docs or in `cargo deny` shows
up at the end of a job instead of at the commit that caused it.

## 2026-12-21 `cargo update` at the start of every job

**Decision**: every job starts with `cargo update`; a changed `Cargo.lock` passes the quick
gate and is committed on its own, `chore: bump deps`, before any other change (AGENTS.md
rule 7, WORKFLOW.md phase 0). **Why**: the work is built and tested against current
dependencies, and the bump can be cherry-picked or reverted apart from the work.
**Alternatives**: updating once before a push (the work was tested against stale
dependencies; a break shows up late); folding the lock into the first change (unrelated
churn in that commit). **Cost**: one more commit in most jobs.

## 2026-12-21 Manual upgrades weighed, never silent

**Decision**: after `cargo update`, agents check what it could not apply (new majors) and
new APIs of updated crates; each that would improve the project goes to the user in the QA
selector with its pros, cons and price, and is done only if picked (AGENTS.md rule 7,
WORKFLOW.md phase 0). **Why**: a major upgrade can remove code or speed things up, but it
can also break an interface or raise the MSRV; the user decides with the trade-off in
front of them. **Alternatives**: waiting for dependabot's weekly pull request (no
assessment of what the upgrade buys); upgrading majors without asking (surprise breakage).
**Cost**: one more question in jobs where an upgrade is worth it.

## 2026-12-21 Smallest commits, one changelog commit per job

**Decision**: each commit is the smallest change that stands on its own (builds, passes the
quick gate, carries its tests and the docs it makes true); CHANGELOG lines are written
together in one `docs: update changelog` commit before a push (AGENTS.md rule 2,
WORKFLOW.md § Commits). **Why**: small commits can be cherry-picked onto other branches and
reverted alone; a CHANGELOG line in each commit makes nearly every cherry-pick conflict on
`CHANGELOG.md`. **Alternatives**: the changelog line in each commit (complete commits, but
conflicting cherry-picks); tests, code and docs in separate commits (a fix could be picked
without its regression test, and a test-only commit fails on its own). **Cost**: a
cherry-picked change needs its changelog line picked or written by hand.

## 2026-12-21 The user picks the branch

**Decision**: agents always ask, in the QA selector, which branch a change goes into (a new
branch, the current one, or another), even when nothing else is open (AGENTS.md rule 9).
**Why**: where a change lands (a pull request, a release branch, straight onto the default
branch) is the user's decision, and a wrong guess means moving commits around.
**Alternatives**: always a new `feat/`/`fix/` branch (wrong when the user works on one
branch, or wants the change on an existing one). **Cost**: one question in every job.

## 2026-12-21 Skills in `.agents/skills`, linked for Claude Code

**Decision**: the skills live in `.agents/skills/`, which Codex and Antigravity read; the
symbolic link `.claude/skills` points there for Claude Code, which reads only
`.claude/skills/`. **Why**: one copy of each skill for every agent; the vendor-neutral path
is read by two of the three without help. **Alternatives**: a copy per agent (they drift
apart); `.claude/skills` as the real directory and `.agents/skills` as the link (the same,
with the link on the side of the agents that read the shared path). **Cost**: a Windows
clone without symbolic links enabled (`core.symlinks`) gets a text file instead of the
link, and Claude Code finds no skills there.

## 2026-12-21 One `AGENTS.md` for every coding agent

**Decision**: `AGENTS.md` holds the instructions for every agent, with a table of what
each one reads, where its skills are and which tool is its QA selector (Claude Code
`AskUserQuestion`, Codex `request_user_input`, Antigravity `ask_question`), and how to
ask without one. `CLAUDE.md` only imports it (`@AGENTS.md`), because Claude Code reads
`AGENTS.md` itself only when there is no `CLAUDE.md`. **Why**: Codex, Antigravity and most
other agents read `AGENTS.md`; one file means no two agents follow different rules
(AGENTS.md rule 12). Procedures stay in `docs/agents/` and the skills, so `AGENTS.md`
stays short, well under Codex's 32 KiB and Antigravity's 24 KB per-file limits.
**Alternatives**: a file per agent (`CLAUDE.md`, `GEMINI.md`, ...) with copied rules
(they drift apart); a symbolic link `CLAUDE.md` → `AGENTS.md` (no place for lines only
Claude Code needs, and Claude Code's editing tools refuse to write through it).

## 2026-12-21 Crates in `crates/`

**Decision**: the crates sit in `crates/`, each in the folder of its name, as in the
template; they were at the repository root. **Why**: the user asked for it: the root keeps
the workspace, docs and scripts apart from the crates, and the layout matches the
template's other projects. **Alternatives**: the crates at the root (the old layout).

## 2026-12-21 `libposhanka` is `poshanka-core`

**Decision**: the domain crate is `poshanka-core` (folder `crates/poshanka-core`, Rust
path `poshanka_core`), the template's name for it, instead of `libposhanka`. **Why**: the
user chose the template's names for this project. crates.io keeps `libposhanka` at its
last version; `poshanka-core` is a new name there. **Alternatives**: keep `libposhanka`
(no rename for dependents, but unlike the template).

## 2026-12-21 crates.io publishing off for now

**Decision**: `deploy.yml`'s crates.io job is commented out; a tag makes the GitHub
release only. **Why**: the user stopped crates.io publishing until they decide what
happens there to the renamed crates. **Alternatives**: keep publishing (it would publish
the new names before that decision).

## 2026-12-21 The crate rules in `crates/README.md`

**Decision**: the crate rules (the graph, what each crate may depend on, who owns what)
moved from `docs/CRATES.md` to `crates/README.md`, where the template keeps them.
**Why**: the user asked for a README at the `crates/` level, as in the way* projects; the
rules are what that README says, so one file holds them. **Alternatives**: keep
`docs/CRATES.md` and add a short `crates/README.md` pointing to it (two files to keep in
step).

## 2026-12-22 The overlay on smithay-client-toolkit

**Decision** (the user, through the QA selector): `poshanka-wayland` is built on
`smithay-client-toolkit` 0.21 (default features off) for the registry, compositor,
outputs (their names, for `[layer].output`), seat, pointer, touch, layer shell, shared
memory and cursor shape; it needs no raw dispatch. Globals are bound at sctk's highest
versions: `wl_compositor` 6 (was 5), `wl_seat` 10 (was 7); `zwlr_layer_shell_v1` 4 and
`wl_output` 4 as before. What changes with it:
- **Buffers**: one shared-memory pool (memfd) for every paint, its slots reused once the
  compositor releases them, and a released buffer of the same size refilled. Before, each
  paint made a file in `/dev/shm`, a pool and a buffer.
- **Cursor**: on enter, the pointer is set to the default arrow through
  `wp_cursor_shape_v1` when the compositor has it; before, the overlay set none.
- **Startup**: the compositor, the layer shell and `wl_shm` are required at connect (an
  error names the missing one); before, a missing layer shell left poshanka running with
  nothing shown.

The configure size handshake (asked sizes checked off by their answers) is unchanged;
sctk acknowledges the configures. **Why**: the user's choice: less protocol code to keep,
at sctk's protocol versions. **Alternatives**: keeping the raw `wayland-client` code.
**Cost**: a dependency with its own release pace; `poshanka-wayland` no longer depends
on `tempfile` or `wayland-protocols-wlr`. The overlay still draws at scale 1.


## 2026-12-22 The stack drawn at each surface's scale

**Decision** (the user): poshanka supports HiDPI through the Wayland protocols. Each
surface is drawn at its scale: the compositor's preferred scale from
`wp_fractional_scale_v1`, the buffer mapped back to the logical size with
`wp_viewporter`; without those two, the integer scale sctk tracks
(`wl_surface.preferred_buffer_scale`, or the outputs the surface is on) as the buffer
scale. `poshanka-wayland` takes a `Scene` (the logical size and an image per `Scale`),
says which scales to draw (`Overlay::scales`) and when a surface's scale changed
(`Overlay::rescaled`, and the loop draws again). The cards are laid out once in logical
pixels and painted at each scale (`paint_computed_at`, a uniform transform, so text is
still hinted; icons loaded at their size in device pixels); the stack is laid out in
logical pixels and each card placed at its position times the scale, rounded
(`compose_stack_at`). Clicks and the cards' extents stay logical. A scene drawn before a
scale changed is shown, through the viewport, at the next larger scale it has until it is
drawn again. **Why**: sharp cards on scaled outputs, each output at its own scale, as the
user asked. **Alternatives**: one image at the largest scale for every output (the
compositor shrinks it on the others, softer there); scaling the theme's sizes instead of
the drawing (every size and rounding in the measure code would change). **Cost**: a card
painted once per distinct scale; at scale s, s² the pixels to paint and copy.

## 2026-12-22 Stop signals through signal-hook

**Decision** (the user): the `SIGTERM`/`SIGINT` handlers come from `signal-hook`
(`low_level::pipe::register` on a `UnixStream` pair) instead of hand-written `pipe2`,
`sigaction` and a handler calling `write(2)`; the test raises the signal with
`signal_hook::low_level::raise`. poshanka no longer depends on `libc`. **Why**: the
same self-pipe trick, with `SA_RESTART`, an untouched signal mask and handlers reset by
`exec`, without `unsafe` in poshanka: the feed script's `pre_exec` is its only `unsafe`
block now. **Alternatives**: keep the libc calls (three `unsafe` blocks, chosen before for
having one dependency fewer). **Cost**: a dependency (`signal-hook` and
`signal-hook-registry`).

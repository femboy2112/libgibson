# State of LibGibson

## Executive summary

This is the canonical bird's-eye assessment, including the introductory-cinema consolidation,
not a replacement for [DESIGN](../DESIGN.md). Historical evidence is catalogued
in the [validation index](VALIDATION_INDEX.md).

**Classification: 1.0 — CORE surface frozen, with a well-tested Linux rendering core
and experimental Rust composition/graphics layers.** The CORE Rust API (RELEASE_CONTRACT
§2) and the C ABI (v1) are frozen within 1.x; “core” also describes architectural
responsibility and relative maturity. This is not a promise of universal terminal
compatibility, universal 60 FPS, or modern Rust/C feature parity, and the experimental
layers are not frozen.

**v0.9.2 "clear SIGKILL 2" released (2026-11-27):**
- tag `v0.9.2` → `dd1bac0` on `main`, with `bindings/go/v0.9.2` on the same commit;
- a regular [GitHub release](https://github.com/femboy2112/libgibson/releases/tag/v0.9.2).

It is a patch that adds the experimental `stage::motion` module (#461: `FrameSequence`,
`LayerSlots`, `CueSchedule` and a hidden-quiescence contract test) plus the `stage_motion_kit`
example, additive and Rust-only. The C ABI is unchanged (v1, 67 symbols) and MSRV stays 1.85.
Continuous in-betweens and live capture are deferred to a later 0.9.x, `figure` (#462) is not
qualified, and #444 waits for 0.10.0. The consumer gate was substituted as for 0.9.1. The 4
release assets were built from `dd1bac0` with rustc 1.98.1 using the #429 path remap; after
download all 4 are byte-identical to the build.

**v0.9.1 "clear SIGKILL 1" released (2026-11-26):**
- tag `v0.9.1` → `57e9abc` on `main`, with `bindings/go/v0.9.1` on the same commit;
- a regular [GitHub release](https://github.com/femboy2112/libgibson/releases/tag/v0.9.1).

It is a patch that adds the Settings form primitives (#433): `ui::toggle`, `ui::form_row`,
`Element::error` and `Element::hint`, additive, opt-in and Rust-only. The C ABI is unchanged (v1,
67 symbols) and MSRV stays 1.85. The multi-line text area (#444) waits for 0.10.0. The consumer
gate was substituted as for 0.9.0. The 4 release assets were built from `57e9abc` with rustc
1.98.1 using the #429 path remap; after download all 4 are byte-identical to the build.

**v0.9.0 "clear SIGKILL 0" released (2026-11-26):**
- tag `v0.9.0` → `e17abef` on `main`, with `bindings/go/v0.9.0` on the same commit;
- a regular [GitHub release](https://github.com/femboy2112/libgibson/releases/tag/v0.9.0).

It is a minor with no breaking changes to stable-tier APIs; the experimental `ui::Key` is now
`#[non_exhaustive]` (it adds `Key::Scoped`). One Rust default changes: F1 to F12 are delivered as
`KeyCode::F(n)` (#446); the C ABI still skips them. Everything else is opt-in: the cell encoders
(#436), the capability probe (#437), transitions (#434), the kitty placeholder route (#438, #442),
`toast_lane` (#443), `measure_wrapped` (#448), and the reserved-top inline anchor plus hidden
fullscreen cursor home (#452, with the #453 blank-scrollback fix). The C ABI is unchanged (v1, 67
symbols) and MSRV stays 1.85. The consumer gate was substituted by owner ruling (hosted CI 9/9
including Release preflight on the exact candidate, plus an `abi include bindings` diff of header
comments and the Python version). The 4 release assets were built from `e17abefd` with rustc 1.98.1
using the #429 path remap; after download all 4 are byte-identical to the build, and the build-host
path scan found 0 hits.

**v0.8.1 "clear SIGFPE 1" released (2026-11-20):**
- tag `v0.8.1` → `08f2f71` on `main`, with `bindings/go/v0.8.1` on the same commit;
- a regular [GitHub release](https://github.com/femboy2112/libgibson/releases/tag/v0.8.1).

It is a patch with no library behavior change: the only `src/` change is rustdoc on
`Element::overlay`. The native SDK binaries no longer embed build-host paths (#429), and the inline
popup recipe is documented (#427) and pinned by a regression test (#431). The C ABI is unchanged
(v1, 67 symbols). The 4 release assets were built from the tag with rustc 1.98.1 using the tagged
#429 path remap; after download all 4 are byte-identical to the build, and the private-path scan
found 0 hits.

**v0.8.0 "clear SIGFPE 0" released (2026-11-19):**
- tag `v0.8.0` → `4d58e5a` on `main`, with `bindings/go/v0.8.0` on the same commit;
- a regular [GitHub release](https://github.com/femboy2112/libgibson/releases/tag/v0.8.0).

It is a minor: the experimental `Compiled::geometry_paths` field breaks literal `Compiled { .. }`
constructors, and the experimental Standard/Blades typed `on_press` behavior changes. It adds the
Rust-only `TerminalSession::try_terminal_size` (a fallible size read for consent gates, #425),
fixes #312 (a shifted key in the screen-switch window, #421), and ports layout to taffy 0.15.1 with
byte-identical geometry. It also adds the opt-in `Context::set_inline_resize_bottom_reservation`
(#416) and `set_inline_history_chunking` (#417). The C ABI is unchanged (v1, 67 symbols). Library
code changed in `src/` (session, tty_source, input, renderer, context, layout, stage, ui), from
#402 to #425.

**v0.7.3 "clear SIGBUS 3" released (2026-11-16):**
- tag `v0.7.3` → `64225d4` on `main`, with `bindings/go/v0.7.3` on the same commit;
- a regular [GitHub release](https://github.com/femboy2112/libgibson/releases/tag/v0.7.3).

It adds the opt-in, EXPERIMENTAL `InlineResizePolicy::ReclaimLiveRows`, which gives a clean inline
viewport after a resize on terminals that keep the cursor line on a shrink (#403, #404). The
default `PreserveAbove` is byte-identical to v0.7.2. Library code changed only in
`src/renderer.rs`, `src/context.rs` and `src/lib.rs`.

**v0.7.2 "clear SIGBUS 2" released (2026-11-14):**
- tag `v0.7.2` → `7e7c7b3` on `main`, with `bindings/go/v0.7.2` on the same commit;
- a regular [GitHub release](https://github.com/femboy2112/libgibson/releases/tag/v0.7.2).

It fixes wrapped-text min-content in CORE layout (#391) and promotes the `raster` RGBA compositing
subset (`Rgba`, `RgbaRaster::{new, from_rgba_bytes, width, height, get, pixels}`, `composite_over`,
`flatten`) to CORE (decision 0005). Library code changed only in `src/layout.rs` and rustdoc.

**v0.7.1 "clear SIGBUS 1" released (2026-11-13):**
- tag `v0.7.1` → `835796e` on `main`, with `bindings/go/v0.7.1` on the same commit;
- a regular [GitHub release](https://github.com/femboy2112/libgibson/releases/tag/v0.7.1).

It promotes the `raster` RGB subset (`Rgb`, `MAX_RASTER_DIMENSION`, `FrameError`, `RgbRaster`
except `to_mono_surface`) to CORE (decision 0003) and changes no library code since v0.7.0. It is
the first named release (decision 0004).

**v0.7.0 released (2026-11-13):** the first qualified 0.7 release, from `main` (tag `v0.7.0` →
`1df9690`, with `bindings/go/v0.7.0` on the same commit;
[GitHub release](https://github.com/femboy2112/libgibson/releases/tag/v0.7.0), a regular release
rather than a prerelease). It adds:
- a terminal lease on Linux;
- owner-panic recovery;
- C ABI 59 → 67, additive (ABI v1);
- wrapper parity;
- the API freeze in RELEASE_CONTRACT §2.

There is one behaviour change. After `restore()`, CORE `TerminalSession`/`Context` calls return
`NotConnected` or are `Ok` no-ops, and none of them writes a byte. Gates:
[`V0_7_QUALIFICATION.md`](V0_7_QUALIFICATION.md). The alpha entries below are its history.

**v0.7.0-alpha.6 released (2026-11-13):** a sixth consumer alpha from `main` (tag `v0.7.0-alpha.6` →
`07dd8f2`, [GitHub prerelease](https://github.com/femboy2112/libgibson/releases/tag/v0.7.0-alpha.6)):
after a caught owner-thread panic, the next `Context` write re-enters the alternate screen, hides
the cursor and repaints in full (#375, #328). It also adds termination-signal docs (#374, #268). No
public API change. ABI v1 (67 symbols) unchanged. Not a qualified 0.7.0. `main` now reads
`0.7.0-alpha.6`.

**v0.7.0-alpha.5 released (2026-11-13):** a fifth consumer alpha from `main` (tag `v0.7.0-alpha.5` →
`7de89f0`, [GitHub prerelease](https://github.com/femboy2112/libgibson/releases/tag/v0.7.0-alpha.5)):
`BladesStyle` / `Blades::with_style` / `Blades::with_skin` (experimental), and on Linux a managed
session writes and measures the terminal it acquired, not the process's current fd 1 (#371, see
[TERMINAL_LEASE_CONTRACT.md](TERMINAL_LEASE_CONTRACT.md)). ABI v1 (67 symbols) unchanged. Not a
qualified 0.7.0.

**v0.7.0-alpha.4 released (2026-11-13):** a fourth consumer alpha from `main` (tag `v0.7.0-alpha.4` →
`0a3126a`, [GitHub prerelease](https://github.com/femboy2112/libgibson/releases/tag/v0.7.0-alpha.4)):
`ui::experience` with the E1–E8 consumer contract, `raster::RgbaRaster` / `ui::image_area`,
`gibson::rig` / `gibson::city` / `Camera::basis`, and a `ui::modal` height fix, all experimental.
ABI v1 (67 symbols) unchanged. Not a qualified 0.7.0.

**v0.7.0-alpha.3 released (2026-11-12):** a third consumer alpha from `main` (tag `v0.7.0-alpha.3` →
`b36f0a6`, [GitHub prerelease](https://github.com/femboy2112/libgibson/releases/tag/v0.7.0-alpha.3)):
consumer UI surfaces `ui::progress_steps`, `ui::toned_label`, `ui::image` and
`examples/status_states`. ABI v1 (67 symbols) unchanged. Not a qualified 0.7.0.

**v0.7.0-alpha.2 released (2026-11-12):** a second consumer alpha from `main` (tag `v0.7.0-alpha.2` →
`e0c2504`, [GitHub prerelease](https://github.com/femboy2112/libgibson/releases/tag/v0.7.0-alpha.2)):
textured facades (`Rasterizer::textured_quad`), `gibson::raycast` and `examples/facade_signal`, all
experimental. ABI v1 (67 symbols) unchanged. Not a qualified 0.7.0.

**v0.7.0-alpha.1 released (2026-11-12):** a consumer alpha cut from `main` (tag `v0.7.0-alpha.1` →
`1f37849`, [GitHub prerelease](https://github.com/femboy2112/libgibson/releases/tag/v0.7.0-alpha.1);
native SDK + Python wheel/sdist; no registry, no Go tag) for an external application that pins tags.
It is **not** a qualified 0.7.0; the v0.7 gates in the CHANGELOG remain open. v0.6.0 below remains the maintenance-line release.

**v0.6.0 released (2026-11-08):** [v0.6.0 — Instrumental Renaissance (maintenance-line
release)](https://github.com/femboy2112/libgibson/releases/tag/v0.6.0) is a GitHub Engineering Alpha
prerelease (release state 2 of the Release Contract §1; Linux x86_64; native SDK archive + Python
wheel/sdist attached; not published to crates.io/PyPI/Go proxy). Tag `v0.6.0` (and
`bindings/go/v0.6.0`) → `492d0fe` on the maintenance branch `release/v0.6.0-rc`, not on `main`'s
history: the first release under the maintenance-line exception
([decision 0001](decisions/0001-v0.6.0-release-line.md)). `main` stays `0.7.0-dev` and was not
merged with that branch. The source-version baseline `9a899e1` (0.6.0 prepared in source on `main`)
is never tagged; the released tree adds reviewed backports of the `main` fixes for #264, #269/#15,
#259 and #285, plus release engineering (the #297 disclosure and the approved policy text and
checker). The install instructions use v0.6.0. **Known limit (#297):** a headless C context's
ANSI capture grows for its lifetime and 0.6.0 has no C drain; bound it by replacing the context
past a byte budget (the additive drain is on `main` for v0.7, unreleased, PR #306; #297 closed).
The v0.6 "Instrumental Renaissance" integration merged to `main` through #253 (merge `f6cd8c7`,
after an independent audit approved its exact head `eaa0d1c`). v0.6 adds a live Python↔Rust wire
instrument and instrument-driven
cinema (examples), renderer recovery from partial terminal writes (counted write + flush,
not atomic I/O — Release Contract §9), the text-input glyph-boundary repair, and seven
additive C ABI functions (52 → 59: headless contexts, rendered-output and cell-grid
readback, color-depth selection; `GIBSON_ABI_VERSION` stays 1; MSRV 1.85). Per-gate
evidence and remaining limits: [`V06_QUALIFICATION_LEDGER.md`](V06_QUALIFICATION_LEDGER.md).
Records: [qualification](https://github.com/femboy2112/libgibson/issues/287#issuecomment-6721675144),
[publication](https://github.com/femboy2112/libgibson/issues/287#issuecomment-6721728874);
exact-head CI run 42480198449 (8/8, first attempt), Release Preflight run 42480200825 (PASS).
`main` (0.7.0-dev) exports **67** C ABI symbols (#273, #283, #306, #303, #317),
`GIBSON_ABI_VERSION` still 1. The 2026-11-11 development checkpoint has merged
mouse/screen lease guards (#333), caught-panic input-mode recovery (#329), focus
retries (#327), fresh-candidate release tooling (#337), and wrapper focus/geometry
parity (#325). Fresh installed consumers passed 84 records in five languages with
500 repetitions and hostile controls. A same-host downstream comparison passed
451 default tests on both published v0.6.0 and the exact merged runtime `b459062`;
that witness is scoped and is not a final release-candidate qualification.

**v0.7 remains unqualified.** Managed renderer/output target identity remains
experimental (#338/#339/#343); the separate GPL engine port is not independently
published, and the complete final-SHA release/artifact/resource gates are unpaid.
The math track now includes trusted fixed-fixture M0 research (#336), with no
untrusted TeX, stable math API or integrated high-fidelity terminal-pixel claim.
See the [current engineering handoff](../handoffs/RENAISSANCE_XXX.md) and
[math roadmap](MATH_TYPESETTING_ROADMAP.md). Braille/half-block surfaces alone do
not constitute paper-quality formula rendering.
**v0.7 line since v0.6.0 (unreleased):**
- Bounded headless capture (#306).
- Headless resize parity (#308).
- `Context::enter_interactive` (#309).
- Opt-in exact key-release reporting on kitty-protocol terminals, in Rust (#302) and through the
  C ABI and the framebuffer adapter (#303).
- Python, C++ and Go wrappers covering headless contexts, events, readback and capture
  (#311, #313, #314).
- A Go last-error thread fix (#310).
Status per node: [`V07_EXECUTION_GRAPH.md`](V07_EXECUTION_GRAPH.md).

**v0.5.0 released (2026-10-24; the prior release):** **v0.5.0 — Interactive instruments** is released on
GitHub as an Engineering Alpha (tag → `v0.5.0` at `d8c7b99`, prerelease-flagged, Linux
x86_64; native SDK archive + Python wheel/sdist attached; not published to
crates.io/PyPI/Go proxy). It adds an
experimental, Rust-only instrument platform: spatial input + painted-frame hit-map,
reversible edit sessions/drag gestures with compound undo (explicit `RollbackFailed`),
`gibson::plot` observable geometry and a domain-neutral field view, bounded
frame/command transport with Python<->Rust wire conformance, and the runnable
`instrument_workbench` / `scope_editor` demos. None of it is exposed through the C, C++,
Python or Go wrappers; C ABI stays v1; MSRV 1.85. One CORE Rust source-break: `Node`
gained a public `tag: Option<u32>` field. The cinematic finale is the example
`examples/libgibson_intro_reaction` (no third-party media ships); the instrument-driven
film is deferred to 0.6.0. The v0.4.0 status below is the prior published release.

**Published status (2026-10-02):** **v0.4.0** is released on GitHub as an Engineering Alpha
(tag → `v0.4.0` at `c2f6483`, prerelease-flagged, Linux x86_64; native SDK archive + the
Python wrapper wheel/sdist attached) — **HumanMusic & Audio**: a deliberate additive minor
that adds the experimental, Rust-only `gibson::audio` axis (deterministic offline
synthesis, DSP, WAV, optional `audio-cpal` device output) and HumanMusic, a procedural
composer and checked band driven by semantic style/story state, with Cover Mode and three
sonic worlds (see [HUMAN_MUSIC_ARCHITECTURE.md](HUMAN_MUSIC_ARCHITECTURE.md)). Audio is not
exposed through the C ABI (unchanged at v1); MSRV 1.85; 1,522 tests (18 ignored: the #15
acceptance plus HumanMusic's explicitly-run holdouts, sweeps and listening devices). It
builds on **v0.3.1** (tag → `v0.3.1` at `1010209`) — **Temporal hardening + keyed
compositing**: incremental region accounting (fixes #68), keyed greenscreen compositing and
a surface-local reaction-cut flagship, all **additive** to the experimental Rust-only
`gibson::temporal` axis (850 tests) — and on
**v0.3.0** (tag → `v0.3.0` at `e57cdb2`), the **Temporal
Rendering Milestone**: high-cadence phase-locked frame pacing (`FramePacing`) and split
generation/write per-frame diagnostics (`FrameReport`) as CORE infrastructure, plus an
experimental, Rust-only temporal cell realization axis (`gibson::temporal`) — a static
two-color subcell projector with a bounded, safety-gated residual temporal modulator that
is **static by default** and emits ordinary `Surface`s through the one existing renderer.
The temporal feature's perceptual benefit is setup-dependent and **unproven** (the one
physical experiment is in [TEMPORAL_DISPLAY_VALIDATION.md](TEMPORAL_DISPLAY_VALIDATION.md));
a Vulkan-capable GPU was probed but no `wgpu` backend was built (left unmeasured). It
follows the Europa v0.2.x patch train — v0.2.5 (tag → `6b7096a`), v0.2.4 (`d991c93`),
v0.2.3 (`e219841`), v0.2.2 (`0052dbe`), v0.2.1 (`219a592`) — over the experimental semantic
UI milestone v0.2.0 (2026-09-26; tag → `7a10e60`), itself a deliberate additive minor over
v0.1.1 (2026-09-26; tag → `3789332`) and v0.1.0 (2026-09-25; tag → `a3f1e29`); the C ABI is
unchanged (`GIBSON_ABI_VERSION` 1) and `gibson::audio`/`gibson::temporal`/`gibson::ui` are
EXPERIMENTAL and Rust-only, not CORE. The v0.3.0 release baseline suite was **792 tests (296
unit + 494 integration + 2 doctests)**, with one known-red collision acceptance ignored.
Ecosystem-registry publication (crates.io / PyPI / Go module proxy) remains deferred. The
per-checkpoint test counts and CI run ids below are historical development evidence,
preserved as measured (the historical command tables below preserve the checkpoint they
each measured).

The approved tip `3b67ca23ee6988cc450845977fe2daf017ae6747` was merged through
[PR #1](https://github.com/femboy2112/libgibson/pull/1). Main at the initial audit was
`0b673ccfa50492111352c969d58ebe3cfadfcac1`. Ancestry verification succeeded.
The audit branch, `codex/post-merge-state-audit`, began at that exact main SHA
with a clean worktree. Its first commit (`7bc4f9c`) contains documentation/comment
changes only. A separately authorized public-readiness commit adds repository,
license, CI and Go build hygiene; no core/cinematic behavior is changed. The
publication evidence below supersedes initial D3/D4/license-packaging status.

The post-merge/public-readiness checkpoint passed **536 tests = 226 unit + 310
integration**. The merged introductory cinema passes **574 tests = 226 unit + 348 integration**
and adds Rect/diff, PTY lifecycle, route and cinematic regressions; see [its current validation](INTRODUCTORY_CINEMA.md).
Historical command tables below preserve the checkpoint they measured.

PR #14 merged at `e5ede0a4ab8ff52caa567ee10d45824e42c1ebc6`, with all five
exact-main jobs passing in [run 35960000454](https://github.com/femboy2112/libgibson/actions/runs/35960000454).
The merge fixes the discovered hostile `Rect` arithmetic,
exact changed-coordinate enumeration, and Unix PTY harness cleanup/deadline weaknesses.
D6 API/distribution is RESOLVED via the pre-1.0 release contract (PR #21); D7 general resources and D8 embedding contracts
are implemented and tested on PR #19 (tracked by [#10](https://github.com/femboy2112/libgibson/issues/10)/[#11](https://github.com/femboy2112/libgibson/issues/11)).
The resize investigation also records a queued-input/backpressure follow-up in
[issue #15](https://github.com/femboy2112/libgibson/issues/15).
The native CI loader and Go setup defects were fixed and exercised locally during
public readiness; hosted-runner proof is recorded in the public CI evidence below. Passing the expanded
suite does not erase the remaining findings. See the reproducible probes below.

The subsequent [external agent-native UI campaign](research/AGENT_NATIVE_UI_CAMPAIGN_RESULTS_2026-09-24.md)
built three planned consumers and three post-freeze holdouts on an unchanged
public revision. The separate lab passes 61 tests. G1 interaction identity/routing
showed ergonomic friction with a working public route; no core promotion was
justified. This corroborates bounded expressivity, not arbitrary-UI universality,
comparative ease, or a stable API. Its schema and domain tools remain external.

## Experimental semantic UI branch

`gibson::ui` adds an optional Rust-only facade above the existing substrate:
human-readable semantic components lower to ordinary `Node`s with separate
key/action metadata. Three skins compose palette, chrome, spacing, glyph,
visualization and finite-motion choices. `UiRuntime` owns keyed presentation,
focus and modal capture; the application owns domain selection, editor values,
permissions, toast lifetimes and business outcomes. `App` is a small optional
Context-based loop, not another terminal owner or rendering engine.

This directly addresses the campaign's generic G1 interaction boilerplate
without importing its external harness ontology. It does not retroactively
change that campaign's conclusions or establish universal ease. `raw(Node)`,
shared Surface content, custom components, Scene composition and local SurfaceFx
remain available. Choosing a skin explicitly opts into its designed background
treatment; existing direct-Node/Theme defaults are unchanged.

The layer is **EXPERIMENTAL** and is introduced in the **0.2.0** milestone, now
released on GitHub (Engineering Alpha, prerelease; tag → `v0.2.0` at `7a10e60`).
The **C ABI stays at version 1** (no ABI break). Exit
removal is immediate (no ghosts); mouse hit testing, bubbling, virtualization
and foreign bindings remain deferred. See [usage and boundaries](UI_LAYER.md)
and [exact baseline/branch validation](UI_LAYER_VALIDATION.md). Historical
counts and CI records below still describe their original checkpoints.

## Event delivery evidence

The event-pressure branch passes **591 tests = 226 unit + 365 integration**,
with one explicitly ignored, demonstrably failing collision-delivery acceptance.
The [Event Pressure Lab](EVENT_PRESSURE_LAB.md) investigates #15 without changing
core scheduling or dependencies. Its separate child PTY, monotonic receipt channel,
raw/Crossterm/Context controls, bounded captures and visual replay locate a
readiness-batch consumption defect upstream. Backpressure is one way to create the
polling gap; the standalone quiet reproducer also fails. An additional Context
write delay is a separate synchronous-output contract, not evidence of byte loss.

The supported repair remains **OPEN**. Ordinary diagnostic tests can pass while
the explicitly ignored no-second-key collision acceptance fails; green CI is not
claimed as a fix. #10 long-session retention and #11 embedding ownership remain
open. This work adds example/test diagnostics, not a public tracing framework.

## What LibGibson is

**A cell-framebuffer terminal UI engine with native scrollback/live-region
semantics and experimental compositional animation and software graphics.**

That is sufficient; a new brand or a second engine is unnecessary. The distinctive
core is the boundary between committed terminal history and mutable live content,
with one layout/paint/diff/output model for text, UI and generated graphics.
Rust developers can build inline agent tools, fullscreen consoles, clipped
compositions, deterministic animation, and terminal-native graphical stories.
Foreign-language users have a useful UI/output subset, not the whole visual stack.

The optional frontier adds meaning and presentation above that core: Scene
identifies UI objects; Story sequences semantic events; software graphics produce
ordinary cell surfaces. Neither a narrative model nor a cinematic camera is
required for a minimal CLI.

## Architectural stack

```text
Application state / input dispatch
  ├─ optional ui: components + Skin + keyed actions/motion → Node + interaction map
  ├─ optional StoryDirector: facts, beats, reactions, exact update trace
  │    └─ mounted EffectBundles → Presentation
  ├─ optional Scene: entities + tags + time/effects → ordinary Node tree
  └─ direct ordinary Node tree
                  ↓
        Taffy layout → computed cell rectangles
                  ↓
                Painter
  ordinary subtree → [optional local SurfaceFx] → compositing
                  ↓
             next Surface
                  ↓
       Diff(previous, next Surface)
                  ↓
       AnsiCompiler: runs, styles, cursor motion
                  ↓
       TerminalTransaction: modes + bytes + cursor, counted write + flush
                  ↓
               terminal
```

Parallel producers feed that same painter/compositor: BrailleCanvas,
HalfBlockCanvas, RGB raster, filled 3D, fields, particles and text transitions.
`RasterFx` runs on RGB before cell realization; `SurfaceFx` runs on cells after
subtree painting. They have different semantics and should remain distinct.

Runtime responsibilities, verified in source:

| Owner | Responsibility and boundary |
| --- | --- |
| [Context](../src/context.rs) | Root Node, scheduler, session, renderer; polls input and writes through stdout. Application owns semantic dispatch. |
| [TerminalSession](../src/session.rs) | TTY/headless geometry, passive capability snapshot, raw/alternate/paste modes, best-effort restoration and global panic hook. |
| [Renderer](../src/renderer.rs) | Layout/paint invocation, previous Surface, physical anchor/cursor, inline/fullscreen policy, commits and history insertion. |
| [Scheduler](../src/scheduler.rs) | Dirty scheduling, cadence ceiling and operational stats; not an animation clock owned by Nodes. |
| [Layout](../src/layout.rs) / [Painter](../src/painter.rs) | Taffy tree is rebuilt per layout; Node gets computed rectangles. Painter realizes cells and requested cursor. |
| [Surface](../src/surface.rs) / [Cell](../src/cell.rs) | Graphemes, wide continuations, style/transparent overlays, clipping and ordinary storage. |
| [Diff](../src/diff.rs) / [ANSI](../src/ansi.rs) | Semantic comparison and terminal patch compilation; compiler does not own synchronized-update lifecycle. |
| [Transaction](../src/transaction.rs) | One buffer per transaction, including synchronized-update markers, committed by `commit_counted` (a counted write loop + one flush). This is batching, not an atomicity guarantee: a write can tear after a prefix, and the renderer recovers (see *Partial-write recovery* below). |
| [Input](../src/input.rs), [Focus](../src/focus.rs), [Viewport](../src/viewport.rs) | Key/paste/resize, grapheme editing, focus identity and scroll offsets. No DOM or built-in bubbling. |

Load-bearing boundaries are clean: semantic updates stay upstream; Nodes do not
own story time; generated graphics become Surface content; neither Scene nor
raster3d emits terminal protocol. Removing entity post-processing reveals ordinary
underlying rendering. Post-processing deliberately suppresses that subtree's
hardware cursor when effects could move or erase its insertion point.

Abstraction leaks worth managing: public mutable Context/Renderer/Surface fields
allow callers to violate internal assumptions; Context and session lifecycle assume
process terminal/stdout ownership; the panic hook is global; Scene evaluation
clones Nodes rather than providing a retained incremental layout engine. These
are product-contract questions, not reasons to rewrite the pipeline.

## Core capability matrix

“IMPLEMENTED + TESTED” below means local Linux automated evidence for the named
contract. It does not include every hostile input or every emulator.

| Capability | Status | Evidence / limit |
| --- | --- | --- |
| Primary-screen inline mode; fullscreen | IMPLEMENTED + TESTED | Renderer, whole_renderer_vt100, commit_invariance, PTYs. |
| Lifecycle, cursor, resize/re-anchor | IMPLEMENTED + TESTED; PARTIALLY TESTED across environments | Drop/panic cleanup and PTY input/resize; relative inline anchor, no DSR. Restore errors are best effort. |
| Synchronized updates | IMPLEMENTED + PARTIALLY TESTED | Transaction markers tested; user toggle + TTY enables them, not negotiated support. A display hint, **not** atomic I/O. |
| Partial-write recovery | IMPLEMENTED + TESTED (RXIV) | Commits count delivered bytes: a no-byte failure is retried in place; a torn prefix or failed flush voids the renderer's physical belief — fullscreen re-establishes the screen exactly, inline abandons the torn region. Every cut point swept against a vt100 oracle (`renderer_partial_write`). |
| Differential rendering | IMPLEMENTED + TESTED | Count, exact coordinate spans, affected footprint and bytes are distinct; D2 regression now covered. |
| Scrollback insertion | IMPLEMENTED + TESTED | CSI L fast path or repaint fallback; not universally zero repaint. Passive capability assumptions remain. |
| Structured output / non-TTY | IMPLEMENTED + TESTED | Text/RichText/Node share layout; redirected output is plain text. |
| Raw ANSI escape hatch | IMPLEMENTED + TESTED, caller responsibility | Explicit unchecked paths bypass sanitization; legacy alias noted below. |
| Graphemes / wide glyphs / Unicode input | IMPLEMENTED + TESTED | Cell continuations, clipping, boundary-merging input, paste and width-aware cursor tests; example-level status clipping walks grapheme clusters (RXIV). Emulator width policies may differ. |
| RichText, wrapping, alignment, themes | IMPLEMENTED + TESTED | Cell/layout/structured_output tests. Not a general Markdown or CSS engine. |
| TrueColor / ANSI256 / ANSI16 / Mono | IMPLEMENTED + TESTED | Central quantization and injected capabilities; passive environment inference only. |
| Node tree, flex, stack/overlay, offsets | IMPLEMENTED + TESTED | Taffy, compositor and scene tests; not incremental layout or virtualized lists. |
| Viewport / focus / TextInput | IMPLEMENTED + TESTED | Clipping/pan state, small focus ring, single-line editing. Application dispatches events. |
| Mouse / hierarchical routing | PLANNED | Mouse/focus events are not exposed as a routing system; no capture/bubble tree. |
| Active capability negotiation / DSR anchoring | PLANNED | Capability fields are not implementations of the named protocols. |

## Experimental capabilities and public API

| Layer | Status | Actual contract |
| --- | --- | --- |
| Semantic UI / Skin / UiRuntime / App | EXPERIMENTAL, Rust-only; [branch evidence](UI_LAYER_VALIDATION.md) | Adapter over Node/Theme/FocusRing/SurfaceFx/Context. Typed actions and bounded keyed presentation; no second renderer, no automatic business state or exit ghosts. |
| SceneEntity, IDs/tags and targeting | EXPERIMENTAL + TESTED, Rust-only | Identity around ordinary Node, deterministic targeting/z-order. |
| Effects, sequence/parallel, displacement, loops | EXPERIMENTAL + TESTED, Rust-only | Placement writes ordered; displacements add; finite/loop time deterministic. Independent channels can commute, arbitrary FX chains do not. Interchange holds only under S ∧ C ([SCENE_ALGEBRA_LAWS.md](SCENE_ALGEBRA_LAWS.md)). |
| Entity post-process / spatial masks | EXPERIMENTAL + TESTED, Rust-only | Transparent scratch only when active; ordered SurfaceFx, glyph-safe rect/wipe/radial/band/noise scopes. |
| StoryDirector / reactions / replay | EXPERIMENTAL + TESTED, Rust-only | In-beat actions plus at most one transition per update; exact ordered dt/event replay. Direct facts_mut/jump_to edits are outside trace replay. |
| Braille / HalfBlock canvases | IMPLEMENTED + TESTED, optional Rust graphics | 2×4 binary dots or 1×2 RGB samples per cell; ordinary Surface output. |
| Sub-cell glyph realization / fallback ladder | IMPLEMENTED + TESTED, Rust-only | `SubcellGlyphMode` Braille2×4→HalfBlock1×2→Block→ASCII; `transcode_surface_glyphs` re-realizes a Braille surface (Braille2×4 = identity, so the hero path is byte-identical). Explicit policy/override (`--glyphs=` / `LIBGIBSON_GLYPHS` / Auto; console-safe on `TERM=linux`) — NOT font-repertoire detection. Orthogonal to color; no C ABI added. See [GLYPHS.md](GLYPHS.md). |
| RgbRaster | EXPERIMENTAL + TESTED, Rust-only | Opaque RGB, stored-channel blending, dimensions capped at 2048 per pixel axis; half-block or Mono density realization. |
| Filled triangles / camera / Z buffer | EXPERIMENTAL + TESTED, Rust-only | Six-plane clipping, reciprocal depth, deterministic overlap, Lambert + ambient/emissive + fog; no mesh loader or general renderer backend. |
| RasterFx | EXPERIMENTAL + TESTED, Rust-only | Ordered glow, split, warp, vignette, scanline; reusable workspace exists. |
| FeedbackBuffer | EXPERIMENTAL + TESTED, Rust-only | Explicit dt-driven energy history, reset/resize; equivalent clamped size preserves history. No terminal alpha. |
| Fields / particles / wireframes / glitch / text transitions | IMPLEMENTED + TESTED helpers; experimental scope | Deterministic utilities feeding cells; older helpers do not all share newer raster hostile-input bounds. |
| Replication | IMPLEMENTED + TESTED optional effect helper | Bounded caller-configured branching; public module still has demo-shaped rabbit/cookie vocabulary. |

All modules are publicly exported in [lib.rs](../src/lib.rs); many Scene/Story
symbols are re-exported at crate root. No feature gates separate maturity levels.
Keep UI, Scene, Story, SurfaceFx and RGB/3D/RasterFx **public + experimental**. Tests
justify use and further iteration, not a stable ABI promise. Feature flags may
later separate support tiers or build cost after measurement; they do not solve
API stability by themselves, and these modules have no large graphics dependency.

Overlapping APIs mostly serve distinct levels:

- HalfBlockCanvas is a cell-sized convenience canvas; RgbRaster is bounded opaque
  pixel storage with blending. `Node::surface(Arc<Surface>)` shares storage;
  `Node::raster(Surface)` takes ownership. Neither performs graphical resampling.
- `geom::Projector` is a small wireframe projection helper; `raster3d::Camera`
  supports full frustum/depth geometry. Both reuse vector math.
- `glitch` exposes direct cell mutation; SurfaceFx adds ordered specs and scopes.
  Text dissolve transforms graphemes; Surface dissolve masks realized cells.
- `field` has older canvas-oriented functions; raster_fx contains RGB-oriented
  field helpers. Document their input domains before attempting consolidation.
- `commit`, old dirty-count names and `termframe` aliases preserve compatibility.
  Recommend modern explicit names in new code; do not remove them casually.

Crate documentation now supplies an entrypoint and alpha/ownership boundaries.
API documentation still needs a tested support/stability policy,
FFI ownership contracts and a review of public mutable implementation fields.
Privatization, renaming and feature flags are recommendations, not this audit's edits.

## Demo-local technology and demo strategy

BattleGraph, continuous influence, AcidPlanner memory/scoring, CrashController,
EncounterTrace, VisualHistory/ShotHistory, VisualDirector, camera choreography,
subsystem meshes and final formations belong in `examples/acid_vs_crash/`.
They are a domain model and its projections, not core library concepts.

| Demo | Job | Positioning |
| --- | --- | --- |
| libgibson_intro | Professional Node harness → refracted Surface → information city → Earth | Canonical introductory short film; finite simulated jobs and seekable pure presentation. |
| polished_agent | Practical inline UI, native history, mutable foreground, focus/viewport | Product-oriented example; good next step after Quickstart. |
| hack_the_gibson | Broad act/effect showcase and fictional Hackers homage | Showcase, not minimal API tutorial; shell is simulated. |
| fx_lab | Isolated primitive gallery and regression microscope | Engineering lab; three example tests require explicit invocation. |
| acid_vs_crash | Integrated deterministic model → shots → graphics/UI → terminal | Interactive cinematic battle; default Crash fights, manual interventions remain. |
| agent_chat | Earlier lifecycle/chat example | Legacy example/fixture; manual timing and raw output make it a weaker starting point. |
| perf_probe / resize_test_app | Damage/byte and resize exercise | Probe/fixture, not universal performance certification. |

Legacy flat/cyber projections intentionally preserve comparison and goldens.
Do not delete them as dead code. The intro demonstrates another realization grammar,
without replacing the existing demos or changing Acid battle semantics.

## Language-neutral ABI status

[include/gibson.h](../include/gibson.h) exposes ABI version 1: opaque context,
Node, Line and RichText handles; inline/fullscreen rendering and scheduling;
key/paste/resize input; styled row/column/stack/dim/text/spinner/input/border/rule/rail;
a subset of layout setters; safe commit/insertion; unchecked ANSI; errors/stats.
Stats require exact ABI-version equality and sufficient struct size; larger caller
buffers retain trailing bytes. This is not older-small-struct append compatibility.

C/C++/Python can build useful agent/chat/logging consoles now. They cannot directly
build the Rust cinematic flagship via this ABI: Scene/Story/replay, raster upload,
3D/RasterFx/feedback, viewport/focus state, positioned offsets and modern capability
setters are absent. C++ RAII and Python ctypes are locally smoke-tested; Go cgo
now passes local vet/build/example smoke. Its repo-local packaging is repaired;
there are no Go unit tests; public Go 1.27.1 build/example smoke now also passes.

FFI checks nulls, UTF-8 and raw enum-like integers and catches unwinding at
substantive entry points. It cannot validate arbitrary dangling pointers, lengths,
double frees or unterminated C strings. Ownership transfer (for example,
`gibson_set_root_node` consumes its Node) needs clearer header-wide documentation.
`tf_insert_before_live` is a legacy **raw** alias; its new comment clarifies this
without changing behavior. Do not confuse it with safe modern wrapper aliases.

Near-term priority is core parity, ownership and distributable bindings. Later,
a small versioned raster-upload API may be lower-risk than exporting the whole
cinematic graph. Full Scene ABI, command buffers and serialization each require
validation, lifetime, version and replay-format decisions; choose after Rust
contracts settle. No new ABI is implemented here.

## Test and validation status

Host: Linux x86_64, Ubuntu-based kernel `7.0.0-28-generic`.
Rust `1.97.0-nightly (a5c825cd8 2026-04-14)`; Cargo
`1.97.0-nightly (eb94155a9 2026-04-09)`. This is a local nightly result, not proof
of a minimum stable Rust version. The initial private workflow did not execute. Subsequent public stable-Rust evidence appears below.

At the initial state-audit checkpoint, executed before edits and again after housekeeping:

| Exact command | Baseline | Final |
| --- | --- | --- |
| `cargo fmt --check` | exit 0 | exit 0 |
| `cargo clippy --all-targets --all-features -- -D warnings` | exit 0 | exit 0 |
| `cargo test` | exit 0; 536 passed | exit 0; 536 passed |
| `cargo build --release` | exit 0 | exit 0 |
| `cargo build --examples` | exit 0 | exit 0 |
| `bash scripts/dev/bindings_smoke.sh --asan` | exit 0 | exit 0 |

C, C++, Python and native ASan/UBSan smokes passed; existing script disables
LeakSanitizer. C/C++ sanitizer instrumentation is not whole-Rust ASan coverage.
At that checkpoint the Go executable was absent and the script allowed Go build
failures. Public readiness below adds local Go execution and makes a present but
failing Go toolchain fail the smoke script.

Additional commands: `cargo tree -d` completed; `cargo test --example fx_lab`
passed three tests. An initial `cargo doc --no-deps` succeeded with two broken
FocusRing method-link warnings; those comment links were corrected, and
`RUSTDOCFLAGS="-D warnings" cargo doc --no-deps` then passed. `git diff --check` passed.
Command logs and probe artifacts are run-local under `/tmp/libgibson-post-merge/`;
that directory is not a portable repository dependency. Final branch SHA belongs
in the delivery report rather than self-referential document content.

Test taxonomy:

| Group | What it establishes | Boundary |
| --- | --- | --- |
| 226 source unit tests | Cells, layout, input, scheduling, geometry and semantics | Finite examples, not exhaustive public-input safety. |
| Original audit: 32 integration targets / 310 tests | Composition, diff, ABI, replay, graphics, PTY and fixtures | Some targets import demo modules, so this is also demo maintenance coverage. |
| whole_renderer_vt100 / screen_state_vt100 | Full renderer or diff/compiler bytes reconstruct expected screen | Shared vt100 parser family, not independent emulator consensus. |
| scene/story/acid model tests | One-arrow law, reactions, irregular dt replay, counterfactual choices, visual history/camera equality | Exact recorded input updates; no durable portable replay format. |
| raster3d / raster_fx / surface_fx | Occlusion, clipping, hostile floats, masks, wide cells, deterministic feedback | Newer raster safety does not cover every older helper. |
| PTY integration/demos/resize | Actual input, lifecycle, restoration, typed-input preservation and resize | Unix termios checks are conditional; executed only on Linux here. |
| 51 text goldens + raster probes | Terminal reconstruction plus semantic RGB/depth/diversity checks | Acid text goldens retain legacy flat projections; they do not certify cinematic art. |
| effects_perf / perf_probe | Damage locality, exact/affected/wire separation | Not sustained throughput benchmarks. |

The baseline `cargo test` command took about 92 seconds on this host; visual_goldens
reported about 37 seconds. These are observations, not timing assertions. Golden
captures use fixed wall-clock waits; semantic/raster tests use deterministic time.
Three fx_lab example tests sit outside the default count (536 at the initial audit,
574 on the introductory-cinema branch). Repeated checks at
model/presentation/terminal layers guard distinct boundaries; the former CI's repeated goldens
and PTY commands also duplicate some full-suite execution and can later be tuned.

Highest-value missing coverage is broader generative cell/diff and geometry invariants,
PTY coverage beyond Unix direct children, actual platform/mux runs, sustained graphics
memory/transport, and foreign binding parity. Use property testing first for small
in-process invariants; add cargo-fuzz for parser/FFI-adjacent valid harnesses and
clipping after a corpus and input contracts exist. Do not feed invalid foreign
pointers and call resulting UB a fuzzable safe API contract.

Existing tests reconfirm frozen-frame exact delta/affected/wire **0/0/0**, full
encounter/shot/camera/final-frame replay, and resize re-projection without semantic
advance. Frozen *cells alone* do not imply zero wire if physical cursor or anchor
state changed. The initial state audit did not repeat aesthetic acceptance or a full
manual playthrough. The [intro validation](INTRODUCTORY_CINEMA.md) adds a release PTY
playthrough and rendered-frame inspection; neither is independent human aesthetic acceptance.

## Performance model

Differential output saves terminal work; it does not mean incremental generation.
Layout rebuilds Taffy, painting creates a next Surface, and diff scans rows/cells.
Broad animated RGB scenes naturally change many cells and send many bytes.

| Path | Source-derived cost / allocation | Assessment |
| --- | --- | --- |
| Renderer/layout | New Taffy tree, next Surface, diff runs/byte buffers | Small terminal areas plausible; no retained-layout scaling claim. |
| Scene evaluate | Target vectors, baseline linear scans per entity, z sort, cloned Nodes including hidden | Worst-case baseline lookup O(E²); a concern for large scenes, not observed demo failure. |
| SurfaceFx scopes | Selection mask and partial-scope Surface copy | Local damage does not imply CPU proportional only to selected cells. |
| RGB field | O(pixel count × sources), seven-node demo world | Small fixed source count; straightforward bounded work. |
| raster3d | RGB + f64 depth allocation, triangle clipping vectors, pixel bounding boxes | Real depth; worst case includes overdraw. Not a GPU workload model. |
| RasterFx | Linear passes; glow radius ≤3, at most 49 kernel samples/pixel | Workspace can be reused; convenience apply_chain creates one. |
| Cinematic trails | Rebuild feedback/input and replay ≤48 history samples each paint | Strongest profiling candidate: O(history × pixels), chosen for deterministic reprojection. |
| Demo geometry | Rebuild Vec-backed meshes, rails and fragments each paint | Small bounded forms; allocation reuse merits measurement first. |
| Story trace | Every unfinished update retained, including empty events | Memory grows with duration; no recording opt-out/streaming retention policy. |
| Wire transport | Depends on changed glyphs/colors/cursor operations and terminal consumer | Remote/mux/backpressure may dominate generation. |

References: [Scene evaluation](../src/scene.rs), [graphics realization](../examples/acid_vs_crash/cyber.rs),
[world geometry](../examples/acid_vs_crash/world_geom.rs), [RasterFx](../src/raster_fx.rs).
At 160×40, a full 1×2 raster has 12,800 samples; 48 history passes address 614,400
sample-pixels before multiple per-pass operations. Normal demo dimensions are
far below the 2048² RGB ceiling. At that ceiling, feedback alone is about 108 MiB;
RGB plus f64 depth is about 44 MiB before extra scratch/Surface conversion. The
ceiling is a safety limit, not recommended operating size. Surface, meshes,
particles and application traces do not share a universal allocation cap.

Historical cinematic generator probes were single-digit milliseconds on the dev
host; those are not fresh sustained measurements, terminal FPS, or cheap-laptop
certification. Smaller viewports reduce pixel work without architectural change.
Running well on slow hardware is plausible but **UNVERIFIED**. Measure generation,
layout/paint, diff, compilation, allocation and wire/consumer latency separately
before reusing buffers or caching meshes. Preserve replay/resize purity when caching.

## Platform support and operational CI

| Environment | Status / evidence |
| --- | --- |
| Linux x86_64 | IMPLEMENTED + TESTED locally: Rust, C/C++/Python, PTY and vt100. |
| macOS | UNVERIFIED; no executed host matrix. Python loader currently searches .so paths. |
| Windows / ConPTY | UNVERIFIED; no job or host run. **Named unverified defect, [#292](https://github.com/femboy2112/libgibson/issues/292): key doubling.** crossterm 0.29 reports a console key-up as `KeyEventKind::Release` and LibGibson delivers it on Windows as a second `Event::Key`, so every key arrives twice (read from the source, pinned by a host-independent unit test, never run on Windows). A release filter would drop Alt+numpad characters, which arrive only as a release; the fix is a LibGibson-owned Windows console source (future work). Lifecycle and loader paths also need explicit tests. |
| tmux / screen / SSH | UNVERIFIED; passive environment assumptions and local PTY tests are insufficient. |
| Specific terminal emulator matrix | UNVERIFIED broadly; one parser and local PTY are not certification of every emulator/font. |
| Go | PARTIALLY TESTED: local gccgo 14.2 / Go 1.18 and public Go 1.27.1 vet/build/example smoke; no Go unit tests or platform matrix. |
| Active negotiation / DSR | PLANNED; color inference and relative anchors exist instead. |

Historical private merged-main [Actions run 35941989705](https://github.com/femboy2112/libgibson/actions/runs/35941989705)
failed with **zero Rust steps**; dependent jobs were skipped. Its annotation states
that recent payments failed or the spending limit needs increasing.
At that checkpoint **REMOTE CI: BLOCKED / ENVIRONMENTAL**, neither green nor a demonstrated source
failure. This was verified for the main SHA above, not copied from a prior dossier.
The later audit-tip [run 35942790824](https://github.com/femboy2112/libgibson/actions/runs/35942790824)
also executed zero steps. These billing records remain historical evidence. The
owner-authorized public launch and executed CI results below supersede that status.

## Known blockers and technical debt

D1/D2 and the bounded Unix direct-child portion of D5 are resolved on main
through PR #14, with regressions. Issues #7, #8 and #9 are closed. D3/D4 retain public-run proof; D6 is RESOLVED / IMPLEMENTED + TESTED (release/API/MSRV/distribution contract, PR #21); D7/D8 are implemented and tested on PR #19 (tracked by #10/#11).

| ID | Finding | Evidence and required next check |
| --- | --- | --- |
| D1 | FIXED + LOCAL REGRESSIONS | Saturated half-open Rect endpoints, normalized intersection/shrink and overflow-safe amounts. Debug/release boundary oracle tests. Coordinate 65535 is outside the maximum Surface extent. |
| D2 | FIXED + LOCAL REGRESSIONS | Compact exact spans include erased/removed rows and columns plus wide continuations; an independent union-of-extents oracle checks count/enumeration agreement. Public Rust SurfaceDiff gains a field; exhaustive literals need updating. C ABI unchanged. |
| D3 | RESOLVED + PUBLIC CI VERIFIED | Former literal `$PWD` RUNPATH caused exit 127 (historical probe below). All four workflow C/C++/sanitizer commands now expand `$GITHUB_WORKSPACE`; readelf and execution without LD_LIBRARY_PATH pass; both public binding/sanitizer jobs also execute successfully. |
| D4 | Repository build RESOLVED + PUBLIC SMOKE; distribution remains limited | Correct module/import, normal command example, SRCDIR paths, per-job native build and hard-failing vet/test/build/example. Local gccgo succeeds. Hosted Go 1.27.1 vet/build/example also passes. No Go unit tests; standalone installation remains D6 debt. |
| D5 | FIXED for Unix direct-child harnesses | All four existing captures plus intro tests share nonblocking reads/writes, deadlines, bounded output and kill/reap cleanup on every exit. Fresh builds and assertion-unwind regression. Windows and arbitrary descendants remain outside this tested contract. |
| D6 | Release/API/MSRV/distribution contract — RESOLVED / IMPLEMENTED + TESTED (PR #21) | Pre-1.0 release contract ([RELEASE_CONTRACT.md](RELEASE_CONTRACT.md)): declared + tested **MSRV 1.85** on two independently CI-enforced floors — the *resolved-release* floor (committed lock, `cargo +1.85 check/test --locked --lib`) and the *declared-range* floor (fresh unlocked resolution of declared ranges, `scripts/release/msrv-consumer.sh`); CHANGELOG; Rust API stability tiers (CORE vs experimental); C ABI v1 policy + 52-symbol baseline guard; wrapper ABI-compatibility policy — the C++ `Context` now checks `gibson_abi_version()` at construction and throws on mismatch, matching Python/Go. Publication-free release preflight gates clean-room external C/C++/Python/Go/Rust consumers (the Go consumer builds from a module copy staged **outside** the checkout; the Python wheel/sdist and the Go module root carry the dual license), a staged relocatable native SDK, a deterministic bundle, and enforced third-party-notice freshness. **Release status:** `v0.1.0` is released on GitHub (2026-09-25; tag → `a3f1e29`, prerelease-flagged, Linux x86_64 native SDK attached). **Remaining limitations (separate, not blockers):** no ecosystem-registry publication (no crates.io / PyPI / Go module tag); Linux x86_64 artifact only; no stable 1.0 promise; no macOS/Windows package proof. |
| D7 | Long-session/resource policy — IMPLEMENTED + TESTED (PR #19) | Original finding: the Story trace grew unbounded until completion (measured ~110 MB RSS at 1M ticks under a transition-heavy story). `TraceRetention {All (default)/Bounded(cap)/Disabled}` now bounds **both** the step and beat logs with honest `dropped_steps()`/`dropped_beats()`/`is_complete()`; `drain_trace()` is an external sink; `Bounded(usize::MAX)` arithmetic is saturating-hardened. Resource-retention inventory ([RESOURCE_OWNERSHIP.md](RESOURCE_OWNERSHIP.md)) classifies every structure surveyed; a bounded endurance soak is exercised. Public Surface storage / caller-sized helpers remain caller-owned by contract. Tracked by [issue #10](https://github.com/femboy2112/libgibson/issues/10). |
| D8 | Embedded lifecycle ownership — IMPLEMENTED + TESTED (PR #19) | Original finding: a global panic hook/stdout + best-effort restore suited a single owner, and concurrent contexts, failed writes and host panic-hook integration lacked a product contract. Now: a process-global exclusive terminal lease (Available/Owned/Restoring) rejects a second interactive owner (`AlreadyExists`); one-shot checked `restore()` reports the first error yet still tears down and releases the lease (tested with fd 1 → `/dev/full`); panic restoration is **owner-thread-scoped** — a non-owner worker panic no longer tears down the owner's terminal (proven on a PTY) — and a pre-existing host panic hook is chained. Drop stays best-effort; SIGKILL/abort/OOM/disconnected-tty remain explicitly unsupported. Tracked by [issue #11](https://github.com/femboy2112/libgibson/issues/11). |
| D9 | Queued input under resize/backpressure | [Issue #15](https://github.com/femboy2112/libgibson/issues/15): a delayed key is released by a later key. **REPRODUCED / ISOLATED UPSTREAM, NOT FIXED.** [Event Pressure Lab](EVENT_PRESSURE_LAB.md) supplies a bounded independent raw/Crossterm/Context reproducer. Syscalls show a signal-first batch with both tokens, followed by loss of the remaining TTY token; scratch retention restores delivery. [Upstream #1126](https://github.com/crossterm-rs/crossterm/issues/1126). Production dependencies and runtime remain unchanged; explicit collision acceptance stays red. *Update 2026-11-07:* fixed for LibGibson's own Unix terminal source by #282 (`04c0ad2`; the acceptance is enabled on `main`; v0.6.0 carries the reviewed backport). Not fixed for input read through crossterm's Unix reader (no latched controlling terminal; Windows uses another crossterm backend and is untested), for applications calling that reader directly, or in releases through v0.5.0: crossterm#1128 is unmerged, crates.io is still 0.29.0. |

Historical audit reproducer (now fixed by the consolidation regressions):

```rust
use gibson::{compute_diff, Rect, Style, Surface};
fn main() {
    assert!(std::panic::catch_unwind(||
        Rect::new(65535, 0, 1, 1).intersection(&Rect::new(0, 0, 1, 1))
    ).is_err());
    assert!(std::panic::catch_unwind(||
        Rect::new(0, 0, 1, 1).shrink(32768)
    ).is_err());
    let mut before = Surface::new(8, 1);
    before.print_str(0, 0, "hello", Style::default(), None);
    let diff = compute_diff(Some(&before), &Surface::new(8, 1));
    assert_eq!(diff.exact_changed_cell_count(), 5);
    assert!(diff.exact_changed_cells().is_empty()); // observed contract defect
}
```

Execution used `rustc --edition=2021 /tmp/libgibson-post-merge/probe.rs --extern
gibson=target/debug/deps/libgibson.rlib -L dependency=target/debug/deps -o
/tmp/libgibson-post-merge/probe`, then that binary (exit 0 with caught panics).
Initial scratch compilation had a wrong rlib glob and then a missing print_str
argument; these were probe setup errors, not library failures. The corrected live
probe produced `true`, `true`, and `erase_exact_count=5 exact_coords=[]`.

The original D3 defect was reproduced with these commands (historical failure, now fixed):

```sh
gcc -Iinclude bindings/c/example.c -Ltarget/release -lgibson \
  -Wl,-rpath,'$PWD/target/release' -o /tmp/libgibson-post-merge/ci-rpath-probe
readelf -d /tmp/libgibson-post-merge/ci-rpath-probe
env -u LD_LIBRARY_PATH /tmp/libgibson-post-merge/ci-rpath-probe
```

The literal RUNPATH and exit 127 were observed. No CI permission or billing bypass was
attempted. The earlier suite was green despite D1–D3; the public-readiness exact-command check now covers the D3 fix.

Robustness strengths remain substantial: structured text skips control-containing
graphemes, wide glyph invariants are tested, FFI enums are validated, clipping
bounds newer raster work, nonfinite camera inputs are rejected, and feedback has
explicit history semantics. Raw ANSI and directly mutated public cell storage
are not untrusted-input sandboxes. SIGKILL/abort, allocation failure and broken
terminal I/O are outside unconditional restoration guarantees.

## Repository hygiene and dependencies

At merged baseline: 155 tracked files, 1,883,817 working-tree bytes; largest file
about 80 KiB. No tracked binary, image capture corpus, log, editor swap or root
scratch script was found. Git object storage reported about 4.51 MiB loose objects;
the largest reachable historical blob is also about 80 KiB (checked with
rev-list --objects --all and cat-file). This is not a full forensic history audit. Seven docs
records are preserved and indexed. Their /tmp references are historical artifacts,
not assets needed by a clean checkout. No actionable TODO/FIXME marker backlog
was found; movie labels and test strings are not debt markers.

`cargo tree -d` reports thiserror/thiserror-impl 1.x vs 2.x, syn 2.x vs 3.x, and
unicode-width 0.1 vs 0.2. The older branches come through dev dependencies
portable-pty/vt100. Different parser/render width implementations deserve test
awareness, not forced upgrades. Direct libc and thiserror dependencies have no
source uses found by rg; review with a dependency tool and all targets before
removal. Nothing was upgraded or removed here.

Cargo metadata correctly identifies 0.1.0, edition 2021, repository, readme,
MIT OR Apache-2.0, and rlib/cdylib/staticlib outputs. It lacks rust-version,
keywords/categories and docs.rs configuration. Missing discoverability metadata
is lower priority than MSRV, license completeness, artifact install paths and
package verification. No package was published or history rewritten.

All four development remote tips are ancestors of merged main: cinematic,
agy/next-level-terminal-ui, deepseek/next-level-terminal-ui and
deepseek/visual-fx-frontier. Keep main and the active audit branch. The four
merged branches can be archived or deleted after confirmation; none was deleted.

## Initial audit housekeeping (`7bc4f9c`)

- Added this state assessment and VALIDATION_INDEX; retained all seven historical
  records, their counts and run-local provenance.
- Linked current state/index from README and DESIGN; added ranked post-merge
  priorities to ROADMAP and clarified completed primitives versus planned widgets.
- Corrected README raster constructor signature, the documented /tmp ASan binary's
  runtime library path, and the overclaim that both full license texts are included.
  Licensing terms themselves were not changed; packaging debt remains explicit.
- Marked Scene/Story module APIs experimental, corrected pipeline order and Story
  trace/event ownership wording, and repaired FocusRing rustdoc method links.
- Added a warning comment to the legacy raw insertion alias in termframe.h.

In that initial commit, no implementation, public signature, dependency, workflow, demo, test or ABI behavior
changed. No branches, history, legacy modes or validation evidence were deleted.
The discovered behavioral and workflow issues are follow-up work, not silently
fixed or represented as passing this audit.

## Release readiness and onboarding

An external Rust developer can follow the README's minimal Node/Context example,
then polished_agent or fx_lab. C headers and C/C++/Python examples work from a
checkout. Installation and stability expectations are less clear: crate lib name
is `gibson`, package is `libgibson`; no tested MSRV; Python searches repository
.so locations; C++ includes a repository-relative header; Go requires the native checkout;
full modern API parity is absent. A clean-machine packaging exercise, not another
graphics demo, is the next evidence needed for release confidence.

A serious release should close D1–D6 or explicitly narrow its supported contract,
maintain useful CI, define Linux-first support rather than imply platform parity,
and document stable versus experimental APIs. “Ready to merge the approved
feature work” was not a claim that every public API was release-candidate quality.

## Strategic opportunities and near-term roadmap

Ranked by evidence, not spectacle:

| Priority | Work / why | Dependency | Acceptance criterion | Architectural risk |
| --- | --- | --- | --- | --- |
| P0 | Keep public CI useful; enable owner-selected security settings and main protection | First exact-main public CI is now green | Preserve five executed jobs; require meaningful checks through owner-approved protection; no unreviewed bot merges | LOW |
| P1 | Build on fixed D1/D2 with broader property tests for Rect/Surface/diff reconstruction | Implemented endpoint/delta contracts | Debug/release hostile cases defined; erased/removed coordinates agree with exact count; seeded generative corpus passes | MEDIUM |
| P1 | Extend consolidated Unix PTY harnesses to a platform matrix | Existing stronger demo harness patterns | No stale executable path, zombie child or uninterruptible timeout; resize/input checks retained | LOW |
| P1 | Establish release/API/MSRV/package contract | Useful CI and license review | Minimal Rust/C/Python apps build from documented clean install; full license texts, ownership docs and tested compiler floor | LOW–MEDIUM |
| P1 | Profile sustained graphics and trace retention | Representative deterministic workloads | Separate generation/allocation/wire/consumer metrics, memory trend and slow-reader behavior; no universal FPS claim | MEDIUM |
| P2 | Expand Go wrapper coverage; establish macOS/Windows then tmux/screen/SSH matrix | Toolchains/hosts/native artifacts | Each claimed environment executes input/lifecycle/resize/binding tests; unsupported cells remain explicit | MEDIUM |
| P2 | Evaluate active capabilities/DSR and core ABI parity | Actual terminal failure evidence; stable input/query routing | Query timeout/fallback tests and no input theft; parity requirements agreed before API expansion | MEDIUM–HIGH |
| P2 | Evaluate minimal raster upload versus Scene command ABI | Rust API stabilization and consumer need | Versioned ownership/resource design with two foreign-language consumers and adversarial validation | HIGH |
| P3 | Semantic terminal application runtime with replay/inspection and accessibility | Portable core and mature cross-language contracts | Ordinary CLI and graphical applications share one tested realization/output model, with useful non-graphical fallbacks | HIGH |

The next five moves are P0 operations, core invariant fixes, trustworthy harnesses,
release contracts, then sustained performance evidence. Go/platform work can
proceed when hosts are available. Active negotiation matters, but should not jump
ahead of already-demonstrated defects or become a new protocol feature spree.

## Explicit non-goals and what to stop doing

Do not spend the next round on more Acid shots, meshes, glow, dialogue, widgets,
an ECS, shader language, raymarcher or image protocols. Do not freeze experimental
graphics into C for parity optics, merge overlapping helpers without a user need,
chase test count, or add unindexed validation dossiers. Do not delete historical
proof or legacy projections merely to make the tree look simpler.

The coherent moonshot is **a language-neutral semantic terminal runtime for
ordinary CLI UX and terminal-native graphical applications under one compositional
rendering model**. That requires portable terminal ownership, observable costs,
bounded resource/replay policies, and a usable API across languages. More graphics
alone does not advance that objective now.

## Public repository readiness

**Historical preparation checkpoint: ENGINEERING ALPHA / PUBLIC-READY.**
The repository was still **PRIVATE** when PR #2 merged. The owner subsequently
authorized the visibility switch; the current public CI evidence is recorded below.
No branch deletion, history rewrite or crate publication was performed.

### Exposure gate and accepted disclosure

Before editing, fetched all remotes and verified `7bc4f9c` was exactly one commit
ahead of `0b673cc`, zero behind, with that main commit as its parent and a clean
tree. The initial audit's nine-file diff was documentation/comments only.

Gitleaks **v8.30.1**, downloaded from its official release with checksum verification,
ran with redaction and `--log-opts=--all`. The initial inventory was **57 reachable
commits, 816 objects, 540 unique blobs**. The patch scan covered 56 patch-bearing
commits; a separate `gitleaks dir` scan over every exported reachable blob also
covered merge content. Both scans found no credentials. Current tracked-tree
scanning also found none. No suppressions were added. Supplemental historical
patterns covered private keys, provider tokens, credentials, private hosts,
database URLs, cookies, environment files and personal paths.

That supplemental check found one personal home-directory path in three old
`polished_agent.rs` blobs. It is absent from the current tree. Publication was
paused; the owner explicitly accepted disclosure of their already-public name
and authorized continuation. No other private personal information was identified.
This is an **accepted historical disclosure**, not a claim that history contained
no personal data. Author/committer identities are the expected GitHub noreply and
project identities. Scanner results are bounded evidence, not a proof that no
undiscovered secret exists.

Initial tree: 157 tracked files, 1,927,196 bytes; largest reachable historical
blob 80,044 bytes. No suspicious binary/dump/archive/log corpus was found. No tags
were advertised; the one PR head was already in scanned main ancestry. New
publication changes are scanned again before delivery.

GitHub exposure review enumerated all pages: PR #1, zero ordinary issues/comments/
reviews, 35 Actions runs, 175 jobs, zero executed steps and zero artifacts. All 35
downloaded log ZIPs were empty. The 70 annotations contained billing blocks and
runner-migration notices; no sensitive material was found. New PR text contains
only the public audit and validation summary. Logs and scan receipts are run-local
under `/tmp/libgibson-public-review/`, not repository assets.

### Licensing and workflow preparation

- Complete `LICENSE-MIT` and canonical `LICENSE-APACHE` now accompany the
  `MIT OR Apache-2.0` declaration; terms are unchanged. The Apache text was fetched
  from [Apache's official license](https://www.apache.org/licenses/LICENSE-2.0.txt).
- `LICENSES-THIRD-PARTY.md` is explicitly a direct/dev-dependency inventory,
  cross-checked with locked Cargo metadata/tree. It adds vt100, corrects
  compact_str to MIT, and removes claims about every source line's provenance.
- `SECURITY.md` states alpha support limits and directs sensitive reports to
  GitHub private reporting once the owner enables it; no personal email is added.
- CI uses `contents: read`, no write escalation or repository secrets, ordinary
  `pull_request` (never `pull_request_target`), and credential-free checkouts.
  No publish/deploy path or PR-metadata shell interpolation exists.
- Triggers: main pushes, PRs and manual dispatch. Timeouts: Rust 25 minutes,
  bindings/ASan/Go 15 each, PTY 20. These bound jobs; D5 harness internals remain open.
- Every external action is pinned to an official upstream commit, resolved with
  git refs and GitHub commit/action definitions (including annotated-tag peeling):

| Action | Verified upstream reference | Immutable commit |
| --- | --- | --- |
| actions/checkout | v4.4.0 | `11d5960a326750d5838078e36cf38b85af677262` |
| dtolnay/rust-toolchain | stable | `6bed0761d98439e5a578e2877258200ad565ba87` |
| Swatinem/rust-cache | v2.9.2 | `6323deb102c322ba6fcbdcafc7e3dddab59af2b6` |
| actions/setup-go | v5.6.0 | `40f1582b2485089dde7abd97c1529aa768e1baff` |

Rust-cache saves only on main pushes. Weekly Dependabot updates cover Actions and
Cargo, with no auto-merge. Go caching is disabled because the module has no external
Go dependencies/go.sum. Each native job builds its own release library. Rust and
PTY jobs build fresh examples before tests. Redundant standalone goldens/capability/
effects reruns were removed from Rust CI; all remain in `cargo test`. Separate
FX Lab example tests and strict rustdoc were retained/added.

### Local execution and limits

All of these passed in the public-readiness working tree:

```sh
cargo fmt --check
cargo clippy --all-targets --all-features -- -D warnings
cargo build --examples
cargo test
cargo build --release
RUSTDOCFLAGS="-D warnings" cargo doc --no-deps
cargo test --example fx_lab
bash scripts/dev/bindings_smoke.sh --asan
cargo test --test pty_integration --test pty_resize_torture -- --test-threads=1
git diff --check
cargo package --list --allow-dirty
cargo package --allow-dirty
```

`cargo test`: **536 passed (226 unit + 310 integration)**. FX Lab: **3 passed**.
Explicit PTY integration/resize: **5 passed**. C/C++/Python and native ASan/UBSan
smokes passed (LeakSanitizer remains disabled). Local Rust is still the nightly
recorded above, not evidence for stable Rust/MSRV.

Actionlint **v1.7.12**, YAML invariant checks and an independent source review pass.
Each of the four exact C/C++/ASan workflow command blocks was run with
`GITHUB_WORKSPACE` set to the checkout and `LD_LIBRARY_PATH` removed. `readelf -d`
confirmed an expanded RUNPATH; `env -u LD_LIBRARY_PATH <binary>` passed again for
all four binaries. This closed D3 locally at preparation; the public evidence below now also covers
the hosted runner.

Go now has module `github.com/femboy2112/libgibson/bindings/go`, a normal
`cmd/example` package, corrected imports and `${SRCDIR}` cgo paths. Local
`go vet ./...`, `go test ./...`, `go build ./...`, and `go run ./cmd/example`
(with the explicit native-library path) all exit 0 on Go 1.18 / gccgo 14.2.
There are **no Go test files**; this is compile/example smoke, not exhaustive API
coverage. The smoke script and Go CI no longer mask failures. Hosted stable-Go
verification was pending at preparation and is recorded below; standalone Go
distribution remains open.

The first plain `cargo package --list` refused the uncommitted tree (exit 101);
this was an integrity guard, not a build failure. With explicit `--allow-dirty`,
listing and package build verification passed. The archive contains Cargo.toml,
source, README and both complete licenses. Nothing was published.

### Owner launch sequence

Visibility, dispatch, evidence recording and issue creation are now complete.
The security-settings and branch-protection choices remain with the owner.

1. Settings → General → Danger Zone → Change repository visibility → Public;
   confirm `femboy2112/libgibson`.
2. Immediately run Actions → CI → Run workflow → **main**. An old blocked private
   run is not public CI evidence. Watch Rust, bindings, sanitizers, Go and PTY.
3. Record the exact public-main SHA, run ID and every job result in a small docs
   follow-up. Only successful executed jobs justify **REMOTE CI GREEN**.
4. Enable/check dependency graph, Dependabot alerts/security updates, secret
   scanning/push protection where available, and private vulnerability reporting.
   Keep Actions default token read-only and conservative fork-PR approval. Enable
   full-SHA action policy if offered for this repository/account.
5. After the first green run establishes real check names, protect main with PRs
   and meaningful CI checks. Convert D1/D2/D5/D7/D8 into reproduction/acceptance
   issues; do not delete merged development branches without owner instruction.

GitHub currently documents free **standard GitHub-hosted runners in public
repositories** ([billing policy](https://docs.github.com/en/billing/concepts/product-billing/github-actions)).
That is the expected route past the private-minutes block, not a guarantee that
an account-level issue cannot remain. Diagnose the actual first public run.

## Executed public CI evidence

**Release CI (current):** the v0.1.0 release was gated on exact-main CI
[run 36165658206](https://github.com/femboy2112/libgibson/actions/runs/36165658206)
and Release Preflight
[run 36165709056](https://github.com/femboy2112/libgibson/actions/runs/36165709056),
both green on `a3f1e29` (all six jobs; 657 tests). The first-public-CI record below is
preserved as historical evidence of the initial hosted-runner snapshot.

The owner explicitly authorized publication after accepting the historical personal
path disclosure. The repository is now **PUBLIC**. PR #2 merged readiness work at
`9e8602acca353e4ce3409a792f0135cb6796b9bf`; a manual dispatch immediately followed.

The first public [run 35945512611](https://github.com/femboy2112/libgibson/actions/runs/35945512611)
executed on stable Rust 1.98.1 and failed strict Clippy. That was a real lint failure,
not billing. Two manual canvas-clear loops and one redundant formatting borrow
were replaced with equivalent syntax in [PR #12](https://github.com/femboy2112/libgibson/pull/12).
No rendering/story behavior, public signature, dependency or lint policy changed.
Exact-toolchain local fmt/Clippy and all 536 tests passed before submission; all
five public PR jobs passed in run 35945896281.

**First green exact-public-main run:**
[35946157443](https://github.com/femboy2112/libgibson/actions/runs/35946157443),
commit `aa60036a66413925309f0f6e9d99830a967cf7ff`.

| Job | Executed result |
| --- | --- |
| Rust (fmt, clippy, test, build) | PASS: Rust 1.98.1; fmt, strict all-target Clippy, examples, 536 tests, 3 FX Lab tests, strict rustdoc, release build |
| Bindings (C, C++, Python) | PASS: fresh native release and all three example runs |
| AddressSanitizer (C, C++) | PASS: both ASan/UBSan examples; LeakSanitizer disabled |
| Go bindings | PASS: Go 1.27.1; fresh native build, vet/test/build/example; no Go unit test files |
| PTY integration tests | PASS: fresh examples and five integration/resize tests |

This closes the billing execution gap and D3/D4 hosted-runner uncertainty for this
Linux snapshot. It does not establish an MSRV, exhaustive Go wrapper coverage,
other-platform support, universal performance or release-candidate maturity.
**REMOTE CI GREEN** refers to this exact executed snapshot, not future commits.

Known debt now has public reproductions/contracts and acceptance criteria:
[D1 #7](https://github.com/femboy2112/libgibson/issues/7),
[D2 #8](https://github.com/femboy2112/libgibson/issues/8),
[D5 #9](https://github.com/femboy2112/libgibson/issues/9),
[D7 #10](https://github.com/femboy2112/libgibson/issues/10),
[D8 #11](https://github.com/femboy2112/libgibson/issues/11).
D6's API/MSRV/distribution work is RESOLVED via the pre-1.0 release contract (PR #21). Four initial Dependabot update PRs
were unmerged at this `aa60036` checkpoint. All four subsequently passed public CI
and merged during the [intro consolidation](INTRODUCTORY_CINEMA.md); they are not
part of the older green-main result above.

Settings observed at launch: default Actions token read-only, Actions cannot
approve PR reviews, first-time fork-contributor approval required. Private
vulnerability reporting, secret scanning/push protection and Dependabot security
updates were disabled. The owner should review/enable these and main protection
now that actual check names/results exist. No such settings or branches were
changed automatically.

## Current claim ledger

| Claim | Status | Boundary / next evidence |
| --- | --- | --- |
| Approved cinematic work is on main | VERIFIED | Acid-vs-Crash through PR #1; introductory flagship through PR #14 at e5ede0a. |
| Linux core pipeline works | IMPLEMENTED + TESTED | Merged regressions now cover D1/D2; historical full-run evidence and current intro validation are separately identified. |
| C/C++/Python binding smoke works | IMPLEMENTED + TESTED | Local checkout; sanitizer boundary stated above. |
| Go bindings build and example runs | PARTIALLY TESTED | Local gccgo plus public Go 1.27.1 smoke; no Go unit tests or wider API/platform certification. |
| Windows/macOS/mux/SSH work | UNVERIFIED | Need actual host/terminal matrix. |
| Scene/Story semantics are exercised | EXPERIMENTAL + TESTED | No API freeze; recorded updates only, no portable serialization. |
| RGB/3D/effects work through Unicode cells | EXPERIMENTAL + TESTED | No image protocol; normal Surface/diff output. |
| Replay and frozen 0/0/0 hold | IMPLEMENTED + TESTED | Recorded world/visual history and unchanged physical terminal state. |
| Renderer is uniformly hostile-input hardened | FALSE as a broad claim | Mutable storage and resource policies. |
| Exact changed-coordinate enumeration is complete | IMPLEMENTED + TESTED on main | Erase/removal/wide-glyph oracle; forged public mutable metadata remains caller responsibility. |
| 60 FPS everywhere | DO NOT CLAIM | Cadence ceiling; sustained transport and slow hardware unverified. |
| Remote CI is green | VERIFIED for the recorded public-main snapshot | Run 35960000454 at e5ede0a; five executed jobs passed. Documentation-only research merge 3d9117d also passed run 35961022598. Historical private failures remain preserved. |
| Full modern API is language-neutral | FALSE | Core UI ABI exists; modern composition/graphics remain Rust-only. |
| New aesthetic acceptance was performed | PARTIALLY TESTED | Intro Surface frames inspected and release/PTY paths exercised; independent human taste acceptance remains unverified. |
| Reachable-history credential scan | PASS, accepted privacy disclosure | Gitleaks history + all blobs + supplemental patterns; owner accepted old personal path; bounded detection. |
| Own license packaging | VERIFIED | Complete MIT/Apache texts; Cargo archive verification. |
| Public workflow least privilege | VERIFIED FROM YAML + ACTIONLINT | SHA-pinned, read-only, no persisted checkout credentials/secrets/publish paths; five public CI jobs now pass at the recorded SHA. |
| Native CI loader paths | FIXED + LOCAL EXACT-COMMAND VERIFIED | Four normal/sanitized binaries run without LD_LIBRARY_PATH. |
| Public GitHub CI | IMPLEMENTED + TESTED | Public, exact-main run 35960000454; stable Rust 1.98.1 and Go 1.27.1 evidence. |
| External dynamic-UI expressivity | CORROBORATED in tested domain | Three planned consumers and three post-freeze holdouts; shared model/fixture limits, no core promotion, no universal ease claim. |
| Terminal ownership lease + checked restore (#11) | IMPLEMENTED + TESTED | Megaround branch `claude/runtime-architecture-megaround` / PR #19: process-global lease (Available/Owned/Restoring), a second owner errors with `AlreadyExists`, one-shot `restore()` reports the first error with best-effort completion and releases the lease even on failure, Drop best-effort. Round II: panic restoration is owner-thread-scoped (a recoverable non-owner worker panic no longer tears down the owner's terminal — a real bug proven on a PTY then fixed); the restore-failure path (fd → `/dev/full`) and host-hook chaining are now tested; 7 PTY ownership tests. **#11:** PR #19 is merged and shipped in v0.1.0; the tracking issue may stay open for further platform hardening. |
| Long-session Story trace retention (#10) | IMPLEMENTED + TESTED | Megaround: measured ~40 B/tick, ~40 MiB at 1M ticks, linear/unbounded; `TraceRetention {All (default), Bounded(cap), Disabled}` + `drain_trace` + honest `is_complete()`/`dropped_steps()`. Round II: the *beat* log is bounded too (ping-pong leaked ~44 MiB of beats at 1M ticks), `dropped_beats()` added, `Bounded(usize::MAX)` overflow fixed; resource inventory documented (`docs/RESOURCE_OWNERSHIP.md`) — Facts/Scene are caller-owned domains, not engine leaks. Default `All` preserves prior behavior. **#10:** PR #19 is merged and shipped in v0.1.0; the tracking issue may stay open for further retention work. |
| Crossterm #1126 input starvation (#15) | DIAGNOSED + SHAPE A FILED UPSTREAM (#1128), NOT MERGED / NOT SHIPPED | Megaround + PR #18: CORROBORATED across source, mio `EPOLLET`, runtime delivery counts and strace; the naive drain-to-WouldBlock fix is **proven to hang** on the blocking `VMIN=1` tty fd. Round II: the minimal Shape A fix is implemented and independently verified in an isolated crossterm 0.29.0 clone (stock reproduces the stall, the fix delivers both events with no hang; controls + full suite green), then rebased onto crossterm `master` and **filed upstream as [crossterm#1128](https://github.com/crossterm-rs/crossterm/pull/1128)** (not merged, **NOT vendored**) (`docs/CROSSTERM_1126_FIX_ANALYSIS.md`). **#15 open** — LibGibson still builds on unpatched crossterm 0.29.0. *Update 2026-11-07:* still unpatched crossterm 0.29.0 and #1128 still unmerged; LibGibson's own Unix terminal source (#282, `04c0ad2`) avoids the stall on that path only (see D9). |
| Runtime Observatory diagnostic instrument | IMPLEMENTED + TESTED | Megaround: a live interactive loop over real session machinery (Million-Tick, Ownership-Duel, Restore-Failure, Endurance — the last two run a real supervised probe child under a PTY) plus deterministic `--dump` frames (Million-Tick/Ghost-Key/Ownership-Duel); unobserved layers render `?`; PTY smoke tests cover the live loop. Not built: a live Ghost-Key and Slow-Terminal (the Event Pressure Lab already provides the latter). See `docs/RUNTIME_OBSERVATORY.md`. |
| Project is a release-candidate platform | 1.0 — CORE FROZEN | The CORE Rust API (RELEASE_CONTRACT §2) and C ABI (v1) are frozen as of the 1.0 declaration; the core-contract and distribution work that outranked new features is complete. Linux x86_64, GitHub-only; the GitHub release/tag is the remaining step. |

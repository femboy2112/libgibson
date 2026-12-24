# LibGibson Architectural Roadmap

This document outlines completed work and the planned future milestones for LibGibson.

## Next major development milestone — Gibson World native presentation (P0, 2026-12-03)

> We should stop treating the terminal as libgibson's universe and start treating it as one of libgibson's display devices.

**Owner direction:** implement the native window/compositor architecture as a first-order
priority in parallel with Minerva development, not as a post-consumer-release embellishment.
The next substantial LibGibson feature release must deliver a real, consumer-ready native
presentation path. The release-priority directive, execution order and acceptance checklist
are tracked in [#475](https://github.com/femboy2112/libgibson/issues/475); reconcile the existing
[Gibson World 2.0 architecture and GW0–GW7 plan (#439)](https://github.com/femboy2112/libgibson/pull/439)
with current code. #439 is an open documentation draft, not evidence of implementation.

**Version target:** v0.10.0 is the working next substantial feature milestone under the
pre-1.0 Release Contract; native presentation is also a defining target for the next
literal major version, v1.0.0, subject to the separate CORE freeze and release qualification.
Final numbering remains with the release coordinator/owner; Gibson World 2.0 is a program
name, not package v2.0.0. This direction does not prohibit 0.9.x maintenance or interrupt
the current stable-pin consumer release train.

### Architecture and delivery order

- One semantic world and typed interaction route; native pixels, terminal cells/ANSI and
  offscreen frames are separate projections. Keep source assets at full resolution before
  terminal-specific reduction. Reuse Stage/Experience/RGBA and existing terminal contracts.
- Own a real OS window/event loop and composite retained pixel/text/vector/3D surfaces,
  including a cell-grid compatibility adapter. An embedded terminal, where useful, is a
  PTY + VT parser/history + independently focused surface. Do not overpaint foreign
  emulator windows or use global input hooks.
- First prove a direct software RGBA window presentation with a full-resolution plane,
  legacy cell layer, typed hit dispatch and real native input. Evaluate GPU acceleration
  against evidence; preserve software fallback and the lean terminal-only dependency path.
- Then qualify a useful consumer desktop slice: live conversation, input, menus/settings,
  status and permission controls, animated source-resolution presence plane, optional
  embedded terminal. One application state, no duplicated controller or manual switch maze.
- Make in-place native the normal automatic presentation on a qualified cooperative terminal
  host **only after** consumer qualification. Stock/unsupported terminals remain in-place ANSI
  by default; explicit standalone-window mode and terminal override remain available. Desktop
  launch without a terminal may open a native window. Continue existing maintenance and
  motion/figure work in parallel on compatible seams.
- Release requires exact-candidate terminal regressions, pre-quantization negative controls,
  native window lifecycle/input/DPI/accessibility tests, PTY focus isolation, bounded resource
  use under inference-like load, downstream live testing, SDK/MSRV/ABI qualification and
  honest disclosure of unsupported platforms. No screenshot-only substitute for a live gate.

### HD graphical terminal — terminal roots are a release gate

The flagship native consumer must be a **professional high-definition graphical terminal**,
not a generic GUI with a monospace theme. Target a real 1920×1080 progressive framebuffer
reference (1080p), with dynamic resize and HiDPI rather than a fixed resolution cap.
Qualify both terminal-grade native semantic views and an embeddable real PTY/VT surface.
Preserve terminal keyboard workflow, streaming and scrollback/live-region separation, truecolor,
cell alignment where required, Unicode/font fallback, selection/copy, caret and paste.
Render text directly at physical pixel resolution, with proper glyph rasterization and caching.
Composite full-source-resolution animated character/scene layers independently of terminal
cell reduction, with alpha, clipping, scaling and motion. Never upscale a low-resolution
terminal screenshot to claim HD fidelity.

Release blockers: live HD native reference and offscreen capture, pinned-font layout/legibility
and source-pixel oracles (early-cell-reduction negative control), real PTY/TUI interoperability,
focus isolation, preserved original ANSI/TTY/SSH workflow and exact-head regressions, downstream
live avatar/text fidelity and measured responsiveness under inference-like memory/CPU load.
Use public synthetic assets in library tests. Degrade ambient effects before text or cancellation;
no mandatory GUI dependency in terminal-only builds. See the HD acceptance subsection of
[#475](https://github.com/femboy2112/libgibson/issues/475) for the complete criteria.

### Same-window launch — P0, no compulsory extra window

When launched from a compatible terminal, the native consumer must occupy the **existing
window and launching tab**, returning to the original shell and scrollback on exit or
failure. A terminal session lease is not ownership of the OS window. MATE Terminal's
GTK/VTE host must cooperate; evaluate a minimal MATE/VTE host adapter first, with a
general-purpose LibGibson-compatible terminal host as the fallback design if required.
Do not silently alter the user's installed terminal or desktop defaults.

Separate embeddable surface/event adapters from standalone window ownership. The host
retains its event loop, original VTE/PTY/shell, and scoped tab focus while presenting
the native view. Authenticate any local attachment handshake and restore on close,
cancel or failure. No foreign-window overlays, global input hooks or assumed X11/Wayland
embedding support. Unmodified unsupported terminals stay in-place ANSI by default;
new native windows are explicitly requested (or normal for non-terminal desktop launch).

Release gate: real same-window/same-tab identity, no extra top-level window, native
text/animated RGBA composition, correct resize/input/focus, original shell/scrollback
restoration on exit and crash, two-tab isolation, wrong-tab/unsupported-host negative
controls and explicit separate-window mode. Qualify actual MATE host behavior where
available; record unsupported/unverified cells. See [#475](https://github.com/femboy2112/libgibson/issues/475)
for the full launch/attachment contract.

**Scope boundary:** LibGibson owns presentation, not consumer inference, privileged actions,
private assets, host permissions or application persistence. Terry Davis' Motorcycle
principle: direct, inspectable control over the engine, with minimal platform adapters
instead of an opaque widget framework. This section sets development priority; it does not
declare any previously deferred item completed, change package versions, or authorize a tag.



## Current release (updated 2026-11-26): v0.9.2 "clear SIGKILL 2"

**v0.7.0 was released on 2026-11-13** (Release Contract §1, state 2):
- annotated tag `v0.7.0` → `1df9690` on `main`, with the Go module tag `bindings/go/v0.7.0` on the
  same commit;
- a regular GitHub release, not a prerelease, and not on any registry;
- gates and how each was met: [`docs/V0_7_QUALIFICATION.md`](docs/V0_7_QUALIFICATION.md) and
  [decision 0002](docs/decisions/0002-v0.7.0-qualification.md).

**v0.7.1 "clear SIGBUS 1" was released on 2026-11-13** (state 2):
- annotated tag `v0.7.1` → `835796e` on `main`, with `bindings/go/v0.7.1` on the same commit;
- a regular GitHub [release](https://github.com/femboy2112/libgibson/releases/tag/v0.7.1), not on
  any registry.

It promotes the `raster` RGB subset to CORE
([decision 0003](docs/decisions/0003-raster-rgb-core-promotion.md)), is the first named release
([decision 0004](docs/decisions/0004-release-naming.md)), and changes no library code. Its roadmap
completion audit is in #388.

**v0.7.2 "clear SIGBUS 2" was released on 2026-11-14** (state 2):
- annotated tag `v0.7.2` → `7e7c7b3` on `main`, with `bindings/go/v0.7.2` on the same commit;
- a regular GitHub [release](https://github.com/femboy2112/libgibson/releases/tag/v0.7.2), not on any registry.

It fixes the CORE layout defect #391 and promotes the `raster` RGBA compositing subset to CORE
([decision 0005](docs/decisions/0005-raster-rgba-core-promotion.md)). Its roadmap completion audit
is below and in #400.

**v0.7.3 "clear SIGBUS 3" was released on 2026-11-16** (state 2):
- annotated tag `v0.7.3` → `64225d4` on `main`, with `bindings/go/v0.7.3` on the same commit;
- a regular GitHub [release](https://github.com/femboy2112/libgibson/releases/tag/v0.7.3), not on any registry.

It adds the opt-in
`InlineResizePolicy::ReclaimLiveRows` for the inline resize defect #403. The default is
byte-identical to v0.7.2.

**v0.8.0 "clear SIGFPE 0" was released on 2026-11-19** (state 2):
- annotated tag `v0.8.0` → `4d58e5a` on `main`, with `bindings/go/v0.8.0` on the same commit;
- a regular GitHub [release](https://github.com/femboy2112/libgibson/releases/tag/v0.8.0), not on any registry.

It is a minor: the experimental `Compiled::geometry_paths` field breaks literal `Compiled { .. }`
constructors, and the experimental Standard/Blades typed `on_press` behavior changes. It adds the
fallible `TerminalSession::try_terminal_size` (the LS-4 0.8.0 gate) and fixes #312. The C ABI is
unchanged (v1, 67 symbols). **Consumer gate:** MINERVA's consumer suite on the exact candidate
`3e6d1ce` (the same tree as the merge) passed. Its tests were identical to the 0.7.3 baseline,
with no API breaks for its consumer.

**v0.8.1 "clear SIGFPE 1" was released on 2026-11-20** (state 2):
- annotated tag `v0.8.1` → `08f2f71` on `main`, with `bindings/go/v0.8.1` on the same commit;
- a regular GitHub [release](https://github.com/femboy2112/libgibson/releases/tag/v0.8.1), not on any registry.

It is a patch: no library behavior change; the only `src/` change is rustdoc on
`Element::overlay`. The native SDK binaries no longer embed build-host paths (#429), and the
inline popup recipe is documented (#427) and pinned by a regression test (#431). The C ABI is
unchanged (v1, 67 symbols). **Consumer gate:** the substituted gate (see the status table below)
held. `git diff v0.8.0 v0.8.1 -- src include bindings abi` has only rustdoc `///` lines plus the
Python package version, hosted CI was 9/9, and the bundle gate passed. The release has 4 assets,
built from the tag with rustc 1.98.1 using the tagged #429 path remap. After download, all 4 are
byte-identical to the build, and the private-path scan found 0 hits.

**v0.9.0 "clear SIGKILL 0" was released on 2026-11-26** (state 2):
- annotated tag `v0.9.0` → `e17abef` on `main` (`e17abefd0a6a1d8e254c001965facdd5246bd332`), with
  `bindings/go/v0.9.0` on the same commit;
- a regular GitHub [release](https://github.com/femboy2112/libgibson/releases/tag/v0.9.0), not a
  prerelease, marked Latest, and not on any registry.

It is a minor. Every slice below merged to `main` before the tag.
No breaking changes to stable-tier APIs; C ABI 1 and MSRV 1.85 unchanged. Experimental `ui::Key` is now #[non_exhaustive] (adds Key::Scoped). The name
follows [decision 0004](docs/decisions/0004-release-naming.md) (minor 9 = SIGKILL, patch 0) and is
confirmed by the release coordinator (GOD #126). The C ABI is unchanged (v1, 67 symbols).
**Consumer gate:** substituted by owner ruling (2026-11-26; see the status table below). MINERVA
TRAIN-2 was dropped. The substitute is hosted CI 9/9 including Release preflight on the exact
candidate, plus `git diff v0.8.1 v0.9.0 -- abi include bindings` showing only header comments and
the Python package version. Release gates: H2 `8673674` CI 45794710234 + preflight 45794710227;
H3 `7fde6d5` CI 45797133820 + preflight 45797134207; merged `main` `e17abefd` CI 45799612174 8/8.
The release has 4 assets, built from `e17abefd` with rustc 1.98.1 using the #429 path remap. After
download, all 4 are byte-identical to the build, and the build-host path scan found 0 hits:
- `libgibson-0.9.0-linux-x86_64.tar.gz`, 5873632 B, sha256 `d1fa9709970f450aa858778b75fd58595fb30711072dfb8cb85cfd9f691ee5a2`;
- its `.sha256` file, 102 B, sha256 `fe71887ca26900d30cbac29eebfb132ef6aaa919d399b83c7d1cb7e6121d81ed`;
- the Python wheel, 18166 B, sha256 `686bc5c3a9386a95d3bae360d9f8c78f6a699ecdbd0302e7f3f0a8ad8dbc427b`;
- the Python sdist, 18564 B, sha256 `de586b672b1a14fcf02bbba4b345c14833480ca5b4c1be5c227fa8a09439db12`.

Known non-blocker: #454 (`wire_instrument_fullduplex` fails on a low-RAM laptop; hosted CI is green).

**v0.9.1 "clear SIGKILL 1" was released on 2026-11-26** (state 2):
- annotated tag `v0.9.1` → `57e9abc` on `main` (`57e9abc81fd8908e1599a9d2b3c6a5599d53b6b3`), with
  `bindings/go/v0.9.1` on the same commit;
- a regular GitHub [release](https://github.com/femboy2112/libgibson/releases/tag/v0.9.1), not a
  prerelease, marked Latest, and not on any registry.

It is a patch: the Settings form primitives (#433), additive, opt-in and Rust-only.
The name follows [decision 0004](docs/decisions/0004-release-naming.md) (minor 9 = SIGKILL,
patch 1). The C ABI is unchanged (v1, 67 symbols). Merged `main` `57e9abc` CI run 45826287491 8/8.
The release has 4 assets, built from `57e9abc` with rustc 1.98.1 using the #429 path remap. After
download, all 4 are byte-identical to the build, and the native libraries contain no build-host
paths (the only scan hit is the public sponsor link in the bundled README, as in v0.9.0):
- `libgibson-0.9.1-linux-x86_64.tar.gz`, 5874591 B, sha256 `1d215ec891c46a026be481120edf2014a412b81e06a9250927470c142a48ef57`;
- its `.sha256` file, 102 B, sha256 `c33d9cc4c1b85b4cba56101615f21a7f8c2ddca3a5e6e54ccfd9d9b3014f08de`;
- the Python wheel, 18168 B, sha256 `4914413745cd101f782cfd02d0acc1d3ccfecb6ee9f0a92410ae656b2a29ed9b`;
- the Python sdist, 18561 B, sha256 `c4e03a89303a0edede226d00261a0b31d8491e9e4636c8209472fe01b3f75719`.

**v0.9.2 "clear SIGKILL 2" was released on 2026-11-27** (state 2):
- annotated tag `v0.9.2` → `dd1bac0` on `main` (`dd1bac021db19b5e5077b395a59d3be17f958ce9`), with
  `bindings/go/v0.9.2` on the same commit;
- a regular GitHub [release](https://github.com/femboy2112/libgibson/releases/tag/v0.9.2), not a
  prerelease, marked Latest, and not on any registry.

It is a patch: the experimental `stage::motion` module (#461), additive and Rust-only. The name
follows [decision 0004](docs/decisions/0004-release-naming.md) (minor 9 = SIGKILL, patch 2) and is
confirmed by the release coordinator. The full audit is
[`docs/V0_9_2_COMPLETION_AUDIT.md`](docs/V0_9_2_COMPLETION_AUDIT.md). The C ABI is unchanged (v1,
67 symbols). Merged `main` `dd1bac0` CI run 45918225196 11/11.
The release has 4 assets, built from `dd1bac0` with rustc 1.98.1 using the #429 path remap. After
download, all 4 are byte-identical to the build, and the native libraries contain no build-host
paths (the only scan hit is the public sponsor link in the bundled README, as in v0.9.0):
- `libgibson-0.9.2-linux-x86_64.tar.gz`, 5881292 B, sha256 `157b27f19ef6431c8bef7efe929b3460644ae3c0d5c62d0be7a9ccfceb77b5c4`;
- its `.sha256` file, 102 B, sha256 `d6b56e0ebe4075d74edd7c35b1200131e3911ac69d09285d208055151680acea`;
- the Python wheel, 18168 B, sha256 `bc97b3a502049d3047831d098e7ef13fa3b1aa932642d5e581cd59d1d9dda542`;
- the Python sdist, 18553 B, sha256 `22bc3c5162d7baa04932e19cd1d3378c366df7133d506131769dbd60c2b90f5a`.

#### v0.9.2 completion status (2026-11-26)

| Item | Status | Evidence |
|---|---|---|
| #461 feat(stage): `stage::motion` M5-A G1 `FrameSequence`, G2 `LayerSlots`, G3 `CueSchedule`, G4 hidden-quiescence contract test (EXPERIMENTAL, additive, Rust-only) | **Done** | Merged as `4a86232` (head `5999b7f`: hosted CI run 45907340425 9/9 including the `stage_motion_kit` example build, Release preflight run 45907340415). Narrow gate GREEN at `3234d48` and `e7d2896` (fmt, `stage_motion` 21/21, lib `stage` 3/3, clippy `-D warnings`, `+1.85` check). Assertion-level wrong-value REDs under `docs/evidence/m5a/mutants/` (6/4/9/3 failures, all in `tests/`). Independent review: 0 blockers, fixes in `e7d2896`. Visual checkpoint: kit at `e424e09`, owner verdict "Pass, add live capture" (`docs/evidence/m5a/kit/out/VIEWED.md`). |
| Continuous motion: sprite in-betweens (sub-cell offsets, crossfade) | **Deferred to a later 0.9.x** | `FrameSequence` is documented as the keyframe layer (module docs and CHANGELOG, `5999b7f`). Starts after M5-B Slice 1 qualifies. |
| Live-playback capture with frame-timing metrics | **Deferred to the next motion checkpoint** | Owner verdict, binding on the next checkpoint. |
| #294 resize | **Not in 0.9.2** | Spec #458 has the probe plan only. |
| M5-B `figure` (#462) | **Not in 0.9.2** | Own branch, off-by-default `figure` feature; Slice 1 not qualified. |
| #444 multi-line text area (EXPERIMENTAL) | **Deferred to 0.10.0** (unchanged) | Breaks `ui::Interaction` literals (Release Contract §1). |
| `max_frame_bytes` for the kitty frame plan; prompt editor | **Not in 0.9.2** (unchanged) | Not scheduled. |
| Release gates (exact-head CI incl. Release preflight and the `stage_motion_kit` example build) | **Met** | Merged `main` `dd1bac0` CI run 45918225196 11/11 success. `git diff v0.9.1 v0.9.2 -- abi include bindings` shows only `bindings/python/pyproject.toml` (1 line: the Python package version). |
| Consumer gate | **Substituted**, as for 0.9.0 and 0.9.1 | Additive module that GHOST does not consume yet. Hosted CI on the exact candidate plus the abi/include/bindings diff. GHOST's pin bump to 0.9.2 is gated at its next integration candidate. |

#### v0.9.1 completion status (2026-11-26)

| Item | Status | Evidence |
|---|---|---|
| #433 feat(ui): Settings form primitives (`toggle`, `form_row`, `Element::error`, `Element::hint`; EXPERIMENTAL, opt-in, Rust-only) | **Done** | Merged as `d72de6a`. RED `eee5219`/`8c02326`, GREEN `66e9011` (hosted CI run 45818416972 9/9 incl. Release preflight 45818416965). Consumer requirement: GHOST M3-a. A disabled toggle follows a disabled `choice` (owner ruling via the release coordinator, 2026-11-26). |
| Release gates (exact-head CI incl. Release preflight) | **Met** (observed at H1; H2 differs only in this row) | H1 `590650a`: hosted CI run 45821763261 9/9 success (Rust job 139915550386, MSRV, ASan, Bindings, Go, PTY, Python wire, parser laws) and Release preflight run 45821763072 (job 139915549184). `git diff v0.9.0 590650a -- abi include bindings` shows only the Python package version. Known non-blocker: #454 (local-only `wire_instrument_fullduplex`; hosted CI green). |
| Consumer gate | **Substituted**, as for 0.9.0 | Hosted CI 9/9 including Release preflight on the exact candidate, plus `git diff v0.9.0 <rc> -- abi include bindings` showing only the Python package version. The consumer (GHOST) adopts #433 from the `v0.9.1` tag. |
| #444 multi-line text area (EXPERIMENTAL) | **Deferred to 0.10.0** | Its public `ui::Interaction` fields break literal constructors, which needs a minor (Release Contract §1). Not scheduled yet. |
| `max_frame_bytes` for the kitty frame plan | **Not in 0.9.1** | Was deferred to 0.9.1 by the 0.9.0 table; not scheduled. |
| Prompt editor | **Not in 0.9.1** | Was deferred to 0.9.1 by the 0.9.0 table; not scheduled. |

#### v0.9.0 completion status (2026-11-26)

Each 0.9.0 item, with the evidence that closes it or the recorded deferral that excludes it. A
`pending` row has no evidence yet; its cell is blank on purpose.

| Item | Status | Evidence |
|---|---|---|
| #436 feat(raster): opt-in cell encoders (`CellEncoder`, `to_surface_with`, `ui::image_with`, `allowed_encoder`) | **Done** (opt-in, Rust-only) | Merged as `9e3f9cf`. RED `c3c700c`, GREEN `c560a5d`. The `Stage` raster-plane seam of the design is a later slice. |
| #437 feat(capability): terminal capability probe (pure decision layer, not wired into the live tty path) | **Done** (Rust-only) | Merged as `6377c07`. RED `2d1502f`, GREEN `2b38332`. |
| #434 feat(fx): `SurfaceFx::Offset`/`Blend`, `ui::ViewTransition` and structural `ui::Key::Scoped` (EXPERIMENTAL) | **Done** | Merged as `5854068`. RED `05784e4`, GREEN `5d233aa`. Also RED `3d4003b`, GREEN `8eec49f` for `Key::Scoped`. |
| #438 feat(graphics): kitty graphics placeholder route (`graphics::kitty`, `ui::pixel_image`; EXPERIMENTAL, bytes and cells only, not wired into the renderer) | **Done** (opt-in, Rust-only) | Merged as `f6c525b`. RED `7026610`, GREEN `e51c611`. Also RED `82a07ca` for the source-preserving pixel image element. |
| #442 feat(graphics): kitty frame plan (`graphics::frame::KittyFramePlan`; EXPERIMENTAL, not wired in) | **Done** (opt-in, Rust-only) | Merged as `5370628` (into the #438 branch, landed on `main` with `f6c525b`). RED `4722a89`, GREEN `756be89`. |
| #443 feat(ui): `toast_lane` (EXPERIMENTAL) | **Done** | Merged as `9202e88`. RED `913df4c`, GREEN `ad0abee`. |
| #446 feat(input): `KeyCode::F` function keys F1 to F12 (Rust default behavior change: F1–F12 now delivered, were dropped; C ABI still skips them) | **Done** | Merged as `27a958f`. RED `8a25d62`, GREEN `118ed88`. SPEC UPDATE `44d154e` (GOD #188: F3 with modifiers only via `CSI 13;<mod>~`). The C header gained only a comment; ABI stays 67 symbols. |
| #448 feat(layout): `measure_wrapped` | **Done** | Merged as `8a657fa`. RED `45675ef`, GREEN `7cc3ed7`. |
| #452 feat(renderer): reserved-top inline anchor (`set_inline_full_height_anchor`) and hidden fullscreen cursor home (`set_fullscreen_hidden_cursor_home`), with `Context` wrappers (opt-in, default off) | **Done** (opt-in, Rust-only) | Merged as `2df1d39` (head `5f9b59d`, hosted CI 45792006317 9/9 plus Release preflight 45792006268). Includes #453 (merged into the #452 branch as `5f9b59d`): blank-scrollback blocker found in review; RED `6948a25` (3 tests: fast path and fallback), GREEN `7648b17`. Local `wire_instrument_fullduplex` failure is pre-existing on `27a958f` and tracked in #454 (not a blocker; hosted CI green). |
| Release gates (exact-head CI incl. Release preflight; consumer gate) | **Met** (observed at H2; H3 differs only in this row) | H2 `8673674`: hosted CI run 45794710234 9/9 success (Rust job 139822294076, MSRV, ASan, Bindings, Go, PTY, Python wire, parser laws) and Release preflight run 45794710227 success. Consumer gate: SUBSTITUTED (row below). |
| Consumer gate | **SUBSTITUTED** (owner ruling, 2026-11-26) | The MINERVA TRAIN-2 consumer run was dropped as the v0.9.0 gate. The substitute, all on the exact release candidate: (1) hosted CI 9/9 including Release preflight; (2) `git diff v0.8.1 <rc> -- abi include bindings` shows only header comments (#446) and the Python package version; (3) every 0.9.0 surface except the F1–F12 delivery (#446) is opt-in and default off. The consumer re-pins once, to the `v0.9.0` tag. |
| #444 multi-line text area (EXPERIMENTAL) | **Deferred to 0.9.1** | Recorded deferral (this table). |
| `max_frame_bytes` for the kitty frame plan | **Deferred to 0.9.1** | Recorded deferral (this table). |
| Prompt editor | **Deferred to 0.9.1** | Recorded deferral (this table). |
| Kitty renderer hook | **Out of scope** (parked) | Recorded here; not scheduled. |
| Panic registry | **Out of scope** (parked) | Recorded here; not scheduled. |
| Session wiring | **Out of scope** (parked) | Recorded here; not scheduled. |
| #433 Settings | **Out of scope** (parked) | Recorded here; not scheduled. |

**Not in v0.9.0:**
- Everything in the "Not in v0.8.1" and "Not in v0.8.0" lists carries over, including the items
  deferred to ">= v0.9" there (the v0.8 cross-language functionality section, math typesetting
  (#334), #292, #195, #396). None is scoped into v0.9.0.
- The LS-4 nice-to-haves enumerated under "Not in v0.8.0" are unchanged: neither #436 nor #437
  closes one.

#### v0.8.1 completion status (authoritative, 2026-11-19)

Each 0.8.1 item, with the evidence that closes it or the recorded deferral that excludes it:

| Item | Status | Evidence |
|---|---|---|
| #429 SDK host-path remap + bundle.sh gate | **Done** | Merged as `67e7ac6` (head `79af8f2`, CI 9/9 including Release preflight, which built the SDK on a hosted runner whose home is under `/home/` and passed the gate). The v0.8.0 assets were rebuilt with the same flags; 0 host-path hits. |
| #427 inline popup height docs | **Done** (docs) | Merged as `399de8a` (head `e2d123a`). |
| #431 inline popup reflow regression test | **Done** | Merged as `12e044b` (head `e06a5b4`). RED `64b76e9` failed on "opening the popup changed the live region height" (left 19, right 3); GREEN restores only the pin. |
| v0.8.0 release record | **Done** (docs) | #430 merged as `fdf3e84`. |
| Consumer gate | **SUBSTITUTED** (release coordinator ruling, 2026-11-19) | No MINERVA suite for a docs/test/asset-strings-only patch. The substitute, re-checked at the exact release candidate: (1) `git diff v0.8.0 <rc> -- src include bindings abi` contains only `///` doc lines (plus the Python package version); (2) hosted CI 9/9 including Release preflight; (3) the bundle.sh host-path gate passes. Rationale: compiled behavior is identical to v0.8.0, so a consumer suite would re-measure v0.8.0. |

**Not in v0.8.1:**
- **#410** is still deferred (triage r2 0/200 locally); it stays open.
- **Re-uploading clean v0.7.x SDK assets:** not done, by owner decision (2026-11-19). The published
  v0.7.x assets stay untouched; v0.8.0 is the first release built with the path remap.
- Everything in the "Not in v0.8.0" list below carries over.

#### v0.8.0 completion status (authoritative, 2026-11-19)

Each 0.8.0 item, with the evidence that closes it or the recorded deferral that excludes it:

| Item | Status | Evidence |
|---|---|---|
| #402 deps: port the layout engine to taffy 0.15.1 (supersedes #197) | **Done** | Merged as `8171176`. Geometry byte-identical on the 370-layout dump. Consumer ACK on #402 citing the integrated candidate `07b01bc` (tree `83f7246`); the `PreserveAbove` golden sha256 `22168a18…5220e` is unchanged. |
| #407 fix(ui): isolate hit tags at raw and presented import boundaries | **Done** (behavior change, experimental) | Merged as `7cbeed5`. |
| #408 feat(stage): map semantic subtree actions into one host runtime | **Done** (EXPERIMENTAL, Rust-only) | Merged as `72a6c90`. |
| #409 feat(stage): resolve keyed raster planes after semantic layout | **Done** (EXPERIMENTAL) | Merged as `44dce34`. |
| #411 fix(experience): bind typed buttons and document scoped host routing | **Done** (EXPERIMENTAL behavior change) | Merged as `c064d81`. |
| #412 feat(stage): add explicit-time graphical presentation and frame snapshots | **Done** (EXPERIMENTAL) | Merged as `3cd23fd`. |
| #415 test(stage): compose all three seams in a public host fixture | **Done** (tests only) | Merged as `ff53c7f`. |
| #416 renderer: opt-in bottom reservation for full-height inline reanchors | **Done** (opt-in, Rust-only) | Merged as `7287b61`. |
| #418 inline history insertion in chunks without repainting the viewport (fixes #417) | **Done** (opt-in, Rust-only) | Merged as `68e5302`. |
| #420 roadmap: the v0.8.0 plan | **Done** (docs) | Merged as `c3a9eac`. |
| #421 fix(input): pair a window-tagged shifted symbol with its base-key release (fixes #312) | **Done** (Rust-only; residuals recorded in CHANGELOG) | Merged as `d39e895`. RED-first local gate; 3 coordinator review rounds. |
| #422 deps: libc 0.2.191 with regenerated THIRD-PARTY-NOTICES.md (supersedes #168) | **Done** | Merged as `a1fc00e`. Notices byte-identical. |
| #423 roadmap: v0.8.0 progress | **Done** (docs) | Merged as `fc05a0e`. |
| #424 docs: LS-4 friction #413 and #414 | **Done** (docs, Refs) | Merged as `4120e2f`. |
| #425 feat(session): `TerminalSession::try_terminal_size` | **Done** (additive CORE `session`; LS-4 0.8.0 gate) | Merged as `7c7aa15`. Hosted RED run https://github.com/femboy2112/libgibson/actions/runs/44594381149/job/135808620945, then green. |

**Not in v0.8.0, each with where it is recorded:**
- **`ReclaimLiveRows` as the default** is a recorded deferral (2026-11-19). The default stays `PreserveAbove`; the real kitty and VTE shrink check is a later owner-observed item.
- **#15** is closed (fixed on the owned path by #282). Upstream crossterm #1128 was still open at the cut (2026-11-19).
- **Deferred to >= v0.9:** the v0.8 cross-language functionality section; math typesetting (#334); #292; #195 (rtrb 0.4, held as a draft, audio path frozen); #396 (`ui::App` on-demand loop).
- **LS-4 nice-to-haves (0.9 candidates, enumerated by the LS-4 consumer, 2026-11-19):** `ReclaimLiveRows` default evidence; a rows-at-risk-on-shrink field; a `finish_inline` helper; a wrap/measure helper and a keyed-visibility recipe on `geometry_paths`; a `Context` cursor accessor (F2 caret); an optional ambiguous-width policy.
- **#294** is documented and steered to fullscreen (a terminal-side limit), not an upstream fix.
- **#413 and #414** are documented by #424 and remain open for the LS-4 author review.
- **#410** (flaky-suspect PTY test): deferred to 0.8.x; triage pending (the first window, 2026-11-19, was harness-invalid: every run failed while pre-building the example, before the #410 assertion, so it gave zero observations). A demo-PTY test flake, not library behavior; the re-run result goes on the issue.

#### v0.7.3 completion status (authoritative, 2026-11-16)

Each 0.7.3 item, with the evidence that closes it or the recorded deferral that excludes it:

| Item | Status | Evidence |
|---|---|---|
| #403 inline resize: a clean live viewport without risking committed history | **Done**, opt-in (EXPERIMENTAL) | #404 merged as `7b0d07b` (head `81ffe3a`, CI 43864898163 8/8 plus Release Preflight 43864898171). **Red first:** run 43818836137 on the tests-only commit `df95893`, 5 of 7 failing on v0.7.2, all stale live rows. **Default unchanged:** `PreserveAbove` equals bytes recorded on tag `v0.7.2` (golden sha256 `22168a18…5220e`, 3216 bytes), and a discriminator test shows the opt-in differs. **Real terminal:** tmux shows 1 stale live row per resize step on v0.7.2 and 0 with the opt-in; the PTY/tmux file is 3 of 4 red on v0.7.2 and 4 of 4 green. **vt100 0.16.2 vs 0.18.1 matrix:** in the #403 comment. **Consumer gate:** MINERVA's 2×2 run ({0.7.2, 0.7.3} × {vt100 0.16, 0.18}) on candidate `fda73a1` cleared 0.7.3. Its reds were pre-existing in the consumer, and the raw FLOW bytes under `PreserveAbove` were identical. |
| v0.7.2 release record | **Done** (docs) | #401 merged as `0f116da`. |

**Not in v0.7.3, each with where it is recorded:**
- **`ReclaimLiveRows` as the default** is planned for 0.8, after kitty and VTE are verified to keep the cursor line on a shrink. Its premise and the 0.8 plan are in the #403 comment and on the type. Under the vt100 0.16 model the opt-in can erase history; that is why it is opt-in in a patch.
- **taffy 0.15 (#402, supersedes #197)** is not in 0.7.3 (release coordinator decision). It waits for its own consumer ACK.
- **rtrb 0.4 (#195)** stays held: the audio/PCM path is frozen.
- **`ui::App` on-demand loop (#396)** stays deferred.
- **Carried, unchanged:** #312 (the v0.8.0 fix target), #15 (waits for upstream crossterm #1128), #292 (v0.9).

#### v0.7.2 completion status (authoritative, 2026-11-14)

Each 0.7.2 item, with the evidence that closes it or the recorded deferral that excludes it:

| Item | Status | Evidence |
|---|---|---|
| CORE layout: wrapped text min-content (#391) | **Done** | #392 merged as `1a05095` (head `b32ec2d`, 9/9). Red-first run 43604069947: 5 of 6 new tests fail against unchanged library code. Before/after fixture diff: 18 of 27 byte-identical, 9 changed, all overflow-shaped. MINERVA PTY ACK on `500e229`: 1057 passed, 0 failed, byte-identical to its v0.7.1 baseline. |
| `raster` RGBA compositing subset → CORE (decision 0005) | **Done** (no library code change) | #399 merged as `d9daca9` (head `db3ee89`, 9/9). Guard `tests/raster_rgba_core_surface.rs`. Red mutant run 43613836172 failed the guard as intended (`:157`, 108 vs 109). MINERVA confirmed the call set, and its PTY run on the release candidate `c1bc5b3` passed: 1066 passed, 0 failed, 11 ignored, with the call set compiling against CORE and its captured screens byte-identical to v0.7.1. |
| Terminal lease contract: when to catch SIGHUP/SIGQUIT | **Done** (docs) | #398 merged as `44721fa`. EIO preservation on writes is cited to code. |
| `ui::App` idle cost documented | **Done** (docs) | #395 merged as `79a5c78`. Measured 0.93% of a core vs 0.01% for `run_once` (#390 bench). |
| Development and CI hygiene | **Done** | vt100 0.18: #397 (`b2f5c5a`). unicode-width 0.2.3: #256, with notices regenerated in #393. Release Preflight on `Cargo.lock` and notices: #394. rust-cache 2.9.3: #196. Avatar frame bench: #390. |

**Not in v0.7.2, each with where it is recorded:**
- **taffy 0.15 (#197)** is not in 0.7.2 (release coordinator decision ASC-10). It is a CORE layout engine change, so it needs its own fixture diff and consumer ACK, and the release is not held for it.
- **rtrb 0.4 (#195)** is held, because the audio/PCM path is frozen. See the comment on the PR.
- **`ui::App` on-demand loop** is deferred: no consumer needs it (#396).
- **Protected-region API and named RGBA layer stack** are dropped. The consumer needs neither (MINERVA E-AV gap list; release coordinator decision ASC-6).
- **RGBA `set`, `pixels_mut`, `from_pixels`, `from_rgb` and `downscale_area`** stay EXPERIMENTAL because no consumer uses them (decision 0005).
- **Carried from v0.7, unchanged:**
  - #312 is the named v0.8.0 fix target.
  - #15 waits for upstream crossterm #1128. It is re-checked at the next minor; this is a patch release.
  - #292 is deferred to v0.9.

v0.6.0 (maintenance line, `492d0fe`) is the prior release before 0.7. `v0.7.0-alpha.1` through
`alpha.6` were consumer prereleases from `main`. The v0.7 status below is authoritative. Older
dated v0.7 notes in "Longer-term horizon" are marked superseded where they contradict it.

## Current direction (updated 2026-11-08): v0.6.0 — released from the maintenance line (Renaissance XIV–XVII)

**Canonical roadmap: [issue #191](https://github.com/femboy2112/libgibson/issues/191).** This
section reconciles #191's R6.1–R6.6 workstreams with what is actually built and verified. The
per-gate red/green evidence, mutation controls and remaining limits are in
[`docs/V06_QUALIFICATION_LEDGER.md`](docs/V06_QUALIFICATION_LEDGER.md).

**Baseline.** The consolidated v0.6 integration — the full Renaissance stack (`#241 ← … ← #251`),
the RXIV corrections, the RXV text-input glyph-boundary repair (#252) and the RXVI terminal-write
documentation contract (#254) — **merged to `main` through #253** on 2026-11-05 (merge commit
`f6cd8c7`, parents `2ffdd92` + `eaa0d1c`), after an independent audit approved exactly `eaa0d1c`;
exact-main CI 8/8. RXVII then fixed the event-pressure harness race (#255) and bumped the manifests
to `0.6.0` (merge `9a899e1`, #261), the source-version baseline, which is never tagged.
**v0.6.0 was released on 2026-11-08** (Release Contract §1, state 2): tag `v0.6.0` → `492d0fe` on
`release/v0.6.0-rc`, a GitHub prerelease, not on any registry. `main` has since opened
`0.7.0-dev` for the v0.7 work below ("Longer-term horizon"). The latest published releases are
**v0.7.0-alpha.6**, **v0.7.0-alpha.5** and **v0.7.0-alpha.4** (2026-11-13), **v0.7.0-alpha.3**,
**v0.7.0-alpha.2** and **v0.7.0-alpha.1** (2026-11-12), consumer alphas from `main` `07dd8f2`,
`7de89f0`, `0a3126a`, `b36f0a6`, `e0c2504` and `1f37849`, not a qualified 0.7.0, and
**v0.6.0**; **v0.5.0** (`d8c7b99`, GitHub prerelease) is the prior one. *(Until this bump the section
described the integration as an unmerged candidate.)*

*Update 2026-11-07:* v0.6.0 was not yet tagged or released. A release candidate,
`release/v0.6.0-rc` @ `572e551` (`9a899e1` + the #264, #269, #259 and #285 fixes), passed
exact-head CI (run 42421627573) and Release Preflight (run 42421629285). *Update 2026-11-08:* the
owner chose option A ([#287](https://github.com/femboy2112/libgibson/issues/287)): 0.6.0 is released
from `release/v0.6.0-rc` under the approved maintenance-line exception (Release Contract §1,
[decision 0001](docs/decisions/0001-v0.6.0-release-line.md)) once a final candidate passes every
gate. It was released at `492d0fe` on 2026-11-08. Record of the `572e551`
qualification:
[#287, RXIX comment](https://github.com/femboy2112/libgibson/issues/287#issuecomment-6714185831);
the earlier `1b90b48` qualification stays in
[`V06_QUALIFICATION_LEDGER.md`](docs/V06_QUALIFICATION_LEDGER.md), Renaissance XVIII.

> **State legend.** *Released* = in a published release (v0.6.0, 2026-11-08, or earlier). *Merged* =
> on `main`; the v0.6 items below were merged before the `9a899e1` baseline, which v0.6.0 contains.
> *Deferred* / *Blocked* as stated.

### R6.1 — Instrument-driven cinematic grammar — **completed and verified (merged)**
The interactive live instrument-film (`field_cinema --live --interactive`): a real producer field,
user probe navigation, target selection, the command through the certified tracked channel, the
correlated verdict, the next authoritative field, and a scene-composed response to the **verified**
difference; the scripted `--live` stays the deterministic CI film. TRANSFORM is gated by a typed
effect contract (an ACK is not a change; a high unchanged value is not a change), proven against
four real histories on **rendered surfaces** and a non-Gaussian holdout; causal attribution is
claimed only via a matched counterfactual. *Limits:* the effect contract measures the peak sample
against the requested amplitude (declared per source); auto-advance timing is untested.

### R6.2 — Public consumer ergonomics & interaction depth — **completed and verified (merged)**
The 40×15 scientific instrument (RXII); the display transport carrying origin/anisotropy/zoom
(Gate G); a probe-following ROI window computed against the **physical** terminal (RXIV F), with the
probe painted on screen; grapheme-cluster-safe clipping; strict, bounded, atomically committed
capture files and a causal trace (v2) wired into the instrument (`--trace`) and the film
(`--record` / `--replay-film`). The Wave-3 editor drafts #176/#177 are **superseded** by the merged
`instrument_workbench` (#176 is closed; closing #177 remains the owner's call). **RXV (#252):** the single-line text
editor's last glyph boundary is closed — insertion is single-line and control-free, painting is
safe for any string (a control-bearing or standalone zero-width grapheme becomes one `U+FFFD` cell,
including through `Node::text_input` and the C ABI), and one width contract governs the cursor,
total width, scrolling, painter and layout, verified on a vt100 model and a real PTY.

### R6.3 — Cross-language interaction contracts — **completed with documented limitation**
C ABI v1 at **59** symbols in v0.6.0 (**60** on the v0.7 line, which adds `gibson_push_event`;
`abi/gibson-abi-v1.symbols`, `symbolic`-guarded), frozen `gibson_cell_t`, no version bump. An installed-SDK forcing consumer (staged prefix, pkg-config only)
runs in the CI Bindings job and the release cleanroom; a real-TTY input→state→render loop runs
entirely through the ABI. *Limits:* in v0.6.0 a headless context has no input source (v0.7 adds `gibson_push_event`); there is no sub-cell
pixel raster; C++/Go/Python interactive parity is **not** claimed beyond the existing parity
harnesses ([`docs/SDK_DOOM_HORIZON.md`](docs/SDK_DOOM_HORIZON.md)).
*Update 2026-11-07:* **62** symbols on the v0.7 line: #283 (`da2be76`) adds
`gibson_poll_event_kind` / `gibson_push_event_kind`, which tell a typed U+1001–U+100D from a
`GIBSON_KEY_*` (#274 addressed; legacy `gibson_poll_event` keeps the ambiguity, documented in
`gibson.h`). v0.6.0 stays at 59; `GIBSON_ABI_VERSION` stays 1.
*Update 2026-11-08:* **64**: `gibson_take_rendered_output` / `gibson_clear_rendered_output` let a
C consumer drain or discard a headless context's ANSI capture, which otherwise grows by every
frame (#297).

### R6.4 — Extended graphics / media — **explicitly deferred by design**
`gibson::media` (#186) and `media-deflate` (#188) stay open drafts, promoted only for a concrete
consumer. HumanMusic / C137 / Homosapians research stays frozen with its music-freeze ledger.

### R6.5 — Performance & resource envelopes — **completed with documented limitation**
A measured envelope at an exact SHA ([`docs/V06_PERFORMANCE_ENVELOPE.md`](docs/V06_PERFORMANCE_ENVELOPE.md)):
observation and command→verdict round trips, input→dispatch, scene evaluation, renderer
generation, write+flush, producer cadence, coalescing, retained-byte high-water, RSS and cleanup.
**Partial-write policy:** `TerminalTransaction` is **not** atomic I/O — synchronized-update framing
is a display hint. The renderer counts delivered bytes: a failure that sent nothing is certain (the
retry diffs in place); a torn prefix or an unconfirmed flush voids its physical belief, so the next
fullscreen frame resets SGR, clears and repaints exactly, and an inline region is abandoned to
scrollback and re-allocated (`tests/renderer_partial_write.rs`, every cut point). **RXVI (#254):**
README, DESIGN, FEATURES and the Release Contract had kept describing the transaction as an atomic
write; they now state the counted-write contract above, and `tests/doc_terminal_write_contract.rs`
guards the current documentation against the overclaim.
*Limits:* one host; no display FPS; streaming observation age unmeasured (no producer clock).

### R6.6 — Long-standing terminal issues — **blocked upstream; documented limitation**
Issue **#15**. A real-PTY A/B isolated from LibGibson
([`docs/research/issue15_crossterm_ab/`](docs/research/issue15_crossterm_ab/)) shows stock
crossterm 0.29.0 strands the key in a resize-then-key readiness batch (0/30 delivered) and the
upstream fix #1128 delivers it (30/30). #1128 is unmerged and crates.io is still 0.29.0, so #15
stays open and is **not** claimed fixed; the fork is not adopted. Next probe: re-run the A/B against
the first crossterm release containing #1128, then un-ignore
`event_pressure_pty::context_coincident_lone_key_delivery_acceptance`.
*Update 2026-11-07:* on `main` (0.7.0-dev) and the release candidate, LibGibson reads a Unix
controlling terminal through its own source (#282, `04c0ad2`), which takes a ready key and resize
in the same pass; that acceptance is enabled there. This fixes #15 on that path only:
crossterm#1128 is unmerged and crates.io is still 0.29.0, so `9a899e1`, releases through v0.5.0,
input read through crossterm's Unix reader (no latched controlling terminal; Windows is untested) and applications
that call crossterm's reader directly keep the stall.

### Constraints (unchanged)
GitHub-first prereleases; C ABI v1; Rust MSRV 1.85; `main` merge-commit convention; the PCM audio
golden and HumanMusic research are frozen; **no** tag, GitHub Release, registry (crates.io / PyPI)
publication, supported-default change, or force-push without explicit maintainer authorization. The
integration PR merged only after independent approval of its exact SHA; the v0.6.0 source bump does
not authorize a tag or release. Later merges follow the risk tiers recorded in the qualification
ledger (Tier A low-risk, Tier B runtime/API with independent review, Tier C never without explicit
authorization).

### Longer-term horizon

#### v0.7 completion status (authoritative, 2026-11-13)

Each v0.7 item, with the evidence that closes it or the recorded deferral that excludes it:

| Item | Status | Evidence |
|---|---|---|
| Public raster / input / clock / lifecycle (execution-graph nodes A–I) | **Done** | Merged PRs and oracles per node: [`V07_EXECUTION_GRAPH.md`](docs/V07_EXECUTION_GRAPH.md) table (#262, #263, #265, #266, #271, #273, #276, #278, #279, #283, #284) |
| Node J: GPL adapter | **Done as revised by owner decision** | [Decision 0002](docs/decisions/0002-v0.7.0-qualification.md): satisfied by the in-repo clean-room `bindings/framebuffer_adapter/` (#299). Users supply the GPL engine and WAD themselves. The "Using it with an engine and data you supply" how-to is in its README (#380). No GPL code or game data is published. |
| C terminal size and focus (#298) | **Done** | Merged (ABI 65 → 67) |
| Terminal lease: input, output, geometry, authority | **Done** | #349 (#345), #371, #333, #379 (#330 closed). Contract: [`TERMINAL_LEASE_CONTRACT.md`](docs/TERMINAL_LEASE_CONTRACT.md) |
| Caught owner panic | **Done through `Context`**; bare `TerminalSession` **EXPLICITLY EXCLUDED** | #329, #375. The exclusion (#328) is recorded in the lease contract and the 0.7.0 CHANGELOG. |
| Termination signals | **Done: host-owned** (owner option A) | #374 (#268) |
| External agent-style consumer re-qualified | **Done** | MINERVA canary PASS on the 0.7.0 candidate (V0_7_QUALIFICATION G13) |
| Release prerequisites (CI, preflight, MSRV, ABI, historical clients, five-language parity, PCM golden, notices, review) | **Done for 0.7.0** | V0_7_QUALIFICATION G7–G17; #384 |
| API freeze | **Done**; `raster` RGB subset promoted in 0.7.1 | RELEASE_CONTRACT §2, `tests/doc_release_contract_tiers.rs` (#382); decision 0003, `tests/raster_core_surface.rs` (#386) |
| Resource and latency envelope | **Done** (restated, no new claims) | [`V07_RESOURCE_ENVELOPE.md`](docs/V07_RESOURCE_ENVELOPE.md) (#383) |

**Not done in v0.7, each with where it is recorded:**
- **Windows key doubling (#292)** is **deferred to v0.9.** The execution graph's "Not in v0.7"
  section puts non-Linux qualification in v0.9, and 0.7 is declared Linux x86_64 only.
- **#312**, a shifted key in the screen-switch window, is **deferred to v0.8.0 as a named fix
  target** (owner delegation, release coordinator decision of 2026-11-13). If 0.8.0 ships without
  the fix, it needs a fresh explicit deferral. Fix: window-tagged last-resort pairing (see
  CHANGELOG, [Unreleased]).
- **#15**, crossterm's own reader (upstream #1128), is **deferred until upstream fixes it**
  (owner delegation, release coordinator decision of 2026-11-13). It stays a documented,
  owner-accepted limitation. The upstream status is re-checked at every minor release, starting
  with 0.8.0.
- **Renderer target-binding drafts #338 → #339 → #343** are **not merged, by design**
  (V0_7_QUALIFICATION G3). A standalone `Renderer` on an arbitrary writer is EXPLICITLY EXCLUDED
  in the lease contract.

**v0.8.0 named fix targets:** #312 (fix: window-tagged last-resort pairing, see CHANGELOG).
*Update 2026-11-19:* fixed by #421 (`d39e895`); #312 is closed.

**v0.8 and later are not in 0.7.x.** That covers:
- independent five-language clients with failure codes and lifecycle at parity;
- the 28 documented Rust native-path parity differences;
- math typesetting feasibility (#334);
- the remaining `raster` items, `raster3d`, `ui` and other EXPERIMENTAL promotions;
- terminal/OS matrices (v0.9).

None of these is claimed by 0.7.0 or 0.7.1.

#### Earlier v0.7 notes

*Superseded* marks a statement that the completion status above replaces.

**v0.7 — playable terminal Doom:** public raster / input / clock / lifecycle capabilities and an
actual playable adapter, the GPL adapter kept in a separate repository; execution graph in
[`docs/V07_EXECUTION_GRAPH.md`](docs/V07_EXECUTION_GRAPH.md) (starts from the merged `main`).
*Progress 2026-11-08 (RXX):* the resident-agent contracts are merged: bounded C capture (#306),
headless resize parity (#308), eager interactive entry (#309), and opt-in exact key releases in
Rust, C and the adapter (#302, #303). *[Superseded: v0.7.0 was released 2026-11-13; see the completion status above.]* At that time, v0.7.0 was not yet eligible for publication:
- node J's engine port is local only;
- #298 (C terminal-size and focus) and #292 (Windows) are open;
- no external agent-style consumer has been re-qualified against this `main`;
- the release prerequisites (version, changelog, notices, exact-head CI and preflight, installed
  artifact and contents audit, MSRV, frozen audio goldens) have not been run for a v0.7.0 candidate.
**v0.8 — cross-language functionality** *(deferred to >= v0.9; see "Not in v0.8.0" above)*: independent Rust/C/C++/Python/Go clients built against
installed artifacts and shared semantic fixtures. *Progress 2026-11-08:* the C++, Python and Go
wrappers now reach SUPPORTED for events, geometry, cell readback and text in the shared parity
matrix (#311, #313, #314). Failure codes and lifecycle remain PARTIAL; Rust's native path still
differs on 28 documented records. **v0.9 — portability and stabilization** *(the long-range
plan; v0.9.0 is scoped separately, see its completion status above, and does not deliver this)*:
terminal/OS matrices, performance envelopes, API simplification, recovery behaviour and migration
support. **v1.0 — stable reviewed CORE:** explicit API/ABI compatibility commitments, release
tooling, independently verified support and a documented maintenance model. Optional graphics /
media and sonification are not promoted without a named consumer.

*Update 2026-11-09 (Renaissance XXIV audit; `main` `43bae9a`):* #298 is now merged
(65→67 additive C ABI symbols), five-language onboarding #324 is merged and exact-main CI 8/8
passes. Terminal lease/panic/focus repairs #329/#327/#333 and wrapper parity #325 remain
draft and require integrated exact-head review; v0.7.0 was not released or qualified yet *[superseded: released 2026-11-13]*.
The #312 shifted-key ambiguity is documented, not fixed; #326 demonstrates the missing
press-provenance discriminator. This update supersedes the older #298-open and
external-canary assumptions in the historical 2026-11-08 snapshot above.

*Update 2026-11-11 (Renaissance XXX):* #333/#329/#327 are now merged as bounded
mouse/screen, raw-input/paste and focus repairs; #328/#330 remain open for wider
lifecycle/output acceptance. #325's native wrappers and 84-record five-language
installed parity slice are merged, as is #337's fresh-candidate preflight and
native SDK packaging repair. A downstream v0.6/exact-runtime `b459062` comparison
passed 451 default tests on each input, without retries. It does not qualify
unmeasured pressure or a future release tree. The renderer target/endpoint work
in #338/#339/#343 is still experimental; no v0.7 candidate or release existed yet *[superseded: v0.7.0 released 2026-11-13]*.
Node J's separately published GPL port still needed its deliverable or an explicit
milestone decision *[superseded: decision 0002 revised node J; see the completion status above]*. See [Renaissance XXX](handoffs/RENAISSANCE_XXX.md) for exact
SHAs, receipts and remaining gates. This supersedes the draft/integration status
in the historical November 9 update above.

### v0.8–v1.0 mathematical typesetting — OWNER-REQUESTED / EXPERIMENTAL M0

*M0 checkpoint:* #336 adds four fixed trusted formulas, bounded RGB capture and
headless/reference controls. No arbitrary TeX, default heavyweight dependency,
stable math API or LibGibson-owned high-fidelity pixel display is qualified.

**Goal:** actual mathematical-paper typography *inside LibGibson* (fractions, integrals,
radicals, stretchy delimiters, scripts, matrices, aligned equations, labels), not a
plain Unicode glyph string or a link to an external document. Input need not use
LaTeX syntax; a bounded structured math representation or restricted adapter is valid.
Tracked by [#334](https://github.com/femboy2112/libgibson/issues/334);
the executable research plan and separate acceptance oracles are in
[docs/MATH_TYPESETTING_ROADMAP.md](docs/MATH_TYPESETTING_ROADMAP.md).

- [ ] **v0.8 feasibility** *(deferred to >= v0.9; see "Not in v0.8.0" above)*: evaluate an offline typesetter (for example MathJax/Typst SVG,
  subject to licensing, sandbox and Rust 1.85 dependency compatibility), independently
  verify formula geometry/baselines, render bounded pixels through the existing
  scene and headless capture, and distinguish cell-only approximation from fidelity.
- [ ] **v0.9 opt-in** *(not in v0.9.0, see its completion status above)*: a real layout-aware, copyable/accessibly described math block
  through the one renderer, with a *qualified* terminal pixel-graphics transport
  where available, legible explicit Braille/half-block/ASCII fallback elsewhere,
  and clipping, resize, caching, input safety and CPU/memory budgets tested.
- [ ] **v1.0 contract:** stabilize the math presentation feature only if its physical
  terminal, font, renderer, fidelity and external-consumer gates pass. Otherwise
  keep it optional and experimental without delaying the unrelated CORE freeze.

**No deceptive claim:** current `RgbRaster` / Braille / half-block paths provide
useful *degraded* renditions, not automatically paper-quality typesetting.
Kitty/Sixel/iTerm capability flags exist but protocol support is Unknown by default;
an actual high-fidelity graphics path must be implemented and observed. Mathematical
typesetting is presentation, not proof of the formula's truth. No implicit TeX
command execution, network/file access, unsandboxed subprocess or MSRV bump.
This track is **not a retroactive v0.7.0 release blocker**.

---

## v0.5.0 — Interactive Observable Instruments (RELEASED 2026-10-24, history)

**Status (2026-10-19 snapshot): ROADMAP/PLANNING ONLY; no v0.5.0 release, merge, or new API accepted on main.**
*Update 2026-10-24: the v0.5.0 interactive-instruments milestone is delivered and
**released as v0.5.0** (tag `v0.5.0` → `d8c7b99`, GitHub prerelease; see the 2026-10-24
reconciliation below). The instrument-driven cinematic film moved to 0.6.0.*
When v0.5.0 shipped it was the published release (v0.4.0 the prior one); v0.6.0 was released on 2026-11-08. This section
describes the *v0.5 program as originally proposed*; the historical progress and earlier studies below remain evidence,
not a competing set of current execution priorities.

**New canonical plan:** [docs/V0_5_INTERACTIVE_INSTRUMENTS_ROADMAP.md](docs/V0_5_INTERACTIVE_INSTRUMENTS_ROADMAP.md).  
**Memory-bounded multi-agent handoff:** [docs/V0_5_EXECUTION_HANDOFF.md](docs/V0_5_EXECUTION_HANDOFF.md).  
**External forcing consumer:** [SmartChem 3.0 #125](https://github.com/femboy2112/libgibson/issues/125) and children #126–#146.

The release's organizing purpose shifts from continued **HumanMusic expansion** to a
**domain-neutral, compositional interactive-instrument platform**. Gracefully freeze and
document the ear-accepted/experimental C137 and Homosapians work (including PRs #116,
#123 and #124); no new subjective song/instrument/arrangement refinement is a v0.5
gate. Preserve acoustic reference locks and unresolved evidence rather than
merging unaccepted music.

**Dependency-ordered train:**

1. **R0:** audit accepted main and overlapping draft PR ancestry; preserve music
   results and establish a non-destructive integration branch.
2. **R1–R2:** fix/document clock and terminal-event correctness (#130, #15, #79);
   typed inject/replay (#131), opt-in mouse/focus (#126), world transforms (#128),
   layout-derived hit testing, drag capture and modal occlusion (#127).
3. **R3–R5:** validated high-rate Rust visual frames (#129), bounded snapshots
   separate from reliable commands (#141), minimal geometry editing (#132),
   numeric inspectors (#134), edit transactions (#137), scalar plots/fields/probes
   (#135/#136; reuse PR #81), capture/export (#138). Profile #77/#133 before
   architectural optimization; require #139/#140 truthful fallbacks.
4. **R6:** prove the public interface with a runnable **synthetic** instrument
   workbench (#144), a small Python-producer/Rust-frontend consumer canary and
   observability (#143). No chemistry-specific solver enters LibGibson.
5. **R7:** upgrade the **new** terminal meme intro with the Filthy Frank keyed
   reaction, now showcasing genuine interactive instruments and a frozen,
   provenance-identified soundtrack; test and obtain owner art acceptance.

**Scope boundary:** broad high-throughput C/C++/Python/Go functional parity (#142),
advanced pixel protocols (#146) and optional sonification (#145) remain future
work. The narrow producer bridge does **not** constitute a supported full Python
UI SDK. Preserve v0.4.0 ABI v1 and Rust MSRV 1.85 unless explicitly reviewed.

**Existing draft-history warning:** PR #86's cinematic branch descends from
the scientific plot/spatial-UI work in PRs #81/#83 (which also contain merged-into-
feature-branch PR #85). Integrate by **actual git ancestry**, never blind
double-cherry-picking. The pre-existing owner directive in draft PR #92 for an
upgraded Frank reaction film remains; its old music/auditory shot scope should be
reconciled to the instrument-first plan, not silently overwritten. No version
bump, branch merge, tag or release without explicit maintainer authorization.

**Release stopping rule:** a fresh consumer can draw/edit, inspect, pause/step,
replay and capture a nontrivial domain-neutral instrument using LibGibson's public
APIs with truthful keyboard/mono/real-PTY behavior, bounded resources and
declared remaining limitations. Unit success on disjoint feature branches
does not certify the integrated exact SHA.

### Reconciliation (2026-10-23): plan → implemented-on-branch

The plan above is the **2026-10-19 snapshot** (its train and any SHAs it cites are
that snapshot; they are not re-verified here). As of 2026-10-23 the v0.5 program is
**implemented on a branch and CI-green, but unreleased and unmerged** — `main` is
still frozen at `80706c9` (v0.4.0). The single stabilization candidate is
**[PR #181](https://github.com/femboy2112/libgibson/pull/181)** (branch
`integrate/v0.5-release-merge-gate-2026-10-23`). The states are distinct:

- **Released (on `main`):** v0.4.0 only (`Cargo.toml` is still `0.4.0`; no v0.5 tag).
- **Accepted-on-branch v0.5 (in PR #181, CI-green):** world transforms (#128),
  layout-derived painted hit-map + drag capture + modal occlusion (#127), pointer
  eligibility / inert targets, session-owned mouse/focus lifecycle (#126, #79),
  bounded snapshot/command bridge (#141/#161), immutable shapes + narrow-phase
  `Shape::hit` (#132/#165), numeric inspectors with schema validation (#134),
  reversible edits / compound undo with honest `RollbackFailed` (#137/#166),
  scalar fields/plots/probes (#135/#136, reusing #81), the flagship instrument
  workbench (#144), the `gibson::wire` bounded transport + Python conformance
  (#141), and an independent cold-start consumer (`scope_editor`).
- **Integrated-but-unreleased:** everything in the bullet above lives only on PR #181;
  none of it is on `main` and none of it is in a tagged release.
- **Known bugs / open items:** the `pty_hangup` test's between-polls flake — **fixed
  in this candidate** (terminal identity latched across the liveness transition,
  `src/input.rs`); a deferred bidirectional producer-ack canary (one-way canary +
  conformance shipped); a latent stale-`TargetId` epoch (documented, not yet a
  built witness). `Node` gained a public `tag` field — a source-breaking CORE change
  for raw struct-literal users (see `CHANGELOG.md`); C ABI v1 and MSRV 1.85 unchanged.
- **Outstanding v0.5 release gates:** main branch-protection + required review (the
  owner's merge button); version bump + changelog; a clean release preflight on the
  exact RC; SDK/wrapper artifact review; the upgraded cinematic finale (PR #92) and
  the owner's visual/listening acceptance; explicit release authorization. None are
  satisfied by the development CI matrix alone.

### Reconciliation (2026-10-24): v0.5.0 released

The v0.5 interactive-instruments milestone is **delivered and released as v0.5.0**
on 2026-10-24 (GitHub prerelease, Engineering Alpha, Linux x86_64; tag `v0.5.0` → main
commit `d8c7b99`; `Cargo.toml` and the Python `pyproject.toml` are 0.5.0; CHANGELOG `0.5.0`
entry dated 2026-10-24; `main` is now 0.5.0). Release assets: the native SDK archive
`libgibson-0.5.0-linux-x86_64.tar.gz` (+ `.sha256`), the Python wheel and sdist. v0.4.0 is
the prior release; the 2026-10-23 "outstanding gates" list above is a dated snapshot of
what was open then, superseded by the release. All new surface is experimental
and Rust-only (not exposed through the C, C++, Python or Go wrappers); C ABI stays
version 1; MSRV stays 1.85. The cinematic finale ships as the example
`examples/libgibson_intro_reaction` (no third-party media; original synthesized performer;
real footage only via a local `--clip=PATH`). The **instrument-driven film**
(Workbench/FieldView/plot/producer causal chain in the picture) is **deferred to 0.6.0**;
for 0.5 the instruments ship as separate executable demos.

Music is **frozen** and documented — see
[docs/V0_5_MUSIC_FREEZE_LEDGER.md](docs/V0_5_MUSIC_FREEZE_LEDGER.md); the C137 /
Homosapians research branches are preserved, not merged.

---


> **Current status (2026-10-02):** **v0.4.0** is released on GitHub (Engineering Alpha,
> Linux x86_64; tag → `v0.4.0` at `c2f6483`, prerelease-flagged) — **HumanMusic & Audio**:
> a deliberate additive minor that adds the experimental, Rust-only `gibson::audio` axis
> (deterministic offline synthesis, DSP, WAV, optional `audio-cpal` device output) and
> HumanMusic, a procedural composer and checked band driven by semantic style/story state,
> with Cover Mode and three sonic worlds (see
> [docs/HUMAN_MUSIC_ARCHITECTURE.md](docs/HUMAN_MUSIC_ARCHITECTURE.md)). C ABI unchanged at
> v1; MSRV 1.85; 1,522 tests (18 ignored). It builds on **v0.3.1** (tag → `v0.3.1` at
> `1010209`) — **Temporal hardening + keyed compositing**: incremental region accounting
> (fixes #68), keyed greenscreen compositing and a surface-local reaction-cut flagship that
> composites a keyed subject into the existing intro film, all **additive** to the
> experimental Rust-only `gibson::temporal` axis (850 tests) — and on
> **v0.3.0** (tag → `v0.3.0` at `e57cdb2`), the **Temporal
> Rendering Milestone**: high-cadence phase-locked frame pacing (`FramePacing`) and
> split generation/write per-frame diagnostics (`FrameReport`) as CORE infrastructure,
> plus an experimental, Rust-only temporal cell realization axis (`gibson::temporal`)
> that is **static by default** and emits ordinary `Surface`s through the one existing
> renderer. The temporal feature's perceptual benefit is setup-dependent and **unproven**
> (see [docs/TEMPORAL_DISPLAY_VALIDATION.md](docs/TEMPORAL_DISPLAY_VALIDATION.md)); GPU
> acceleration was probed but left unmeasured. It follows the Europa v0.2.x patch train —
> v0.2.5 (tag → `6b7096a`), v0.2.4 (`d991c93`), v0.2.3 (`e219841`), v0.2.2 (`0052dbe`),
> v0.2.1 (`219a592`) — over the experimental semantic UI milestone v0.2.0 (2026-09-26;
> tag → `7a10e60`), itself a deliberate additive minor over v0.1.1 (tag → `3789332`) and
> v0.1.0 (2026-09-25). The C ABI is unchanged (`GIBSON_ABI_VERSION` 1); `gibson::audio`,
> `gibson::temporal` and `gibson::ui` are EXPERIMENTAL, not CORE. The v0.3.0 suite was
> **792 tests (296 unit + 494 integration + 2 doctests)**.
> Ecosystem-registry publication (crates.io / PyPI / Go module proxy) remains deferred.
> The checkpoint counts and CI run ids below are historical development evidence,
> preserved as measured.

## Post-merge priorities

The approved cinematic branch is merged at `0b673cc`. That checkpoint validated
**536 tests (226 unit + 310 integration)**. Current intro/consolidation evidence is
[recorded separately](docs/INTRODUCTORY_CINEMA.md). See the canonical
[State of LibGibson](docs/STATE_OF_LIBGIBSON.md) for the ranked P0–P3 roadmap,
known correctness gaps and release boundaries, and the
[validation index](docs/VALIDATION_INDEX.md) for historical checkpoints.

Public-readiness preparation now supplies full license files, read-only SHA-pinned
CI, corrected native loader paths, and a Go module/example that passes local Linux
smoke. The owner authorized public visibility. Exact-main public CI now passes all five
jobs: [run 35946157443](https://github.com/femboy2112/libgibson/actions/runs/35946157443)
on `aa60036` (Rust 1.98.1 and Go 1.27.1), the first public checkpoint. This does not establish an MSRV.

PR #14 is merged at `e5ede0a4ab8ff52caa567ee10d45824e42c1ebc6`, containing
flagship tip `11d2cca12430f68eb8fa3de3231827e1176e6c27`. The merged baseline passes
**574 tests (226 unit + 348 integration)** locally on Rust 1.98.1 and all five
exact-main public jobs in [run 35960000454](https://github.com/femboy2112/libgibson/actions/runs/35960000454).
It fixes rectangle arithmetic and exact changed-coordinate reporting, consolidates
bounded Unix PTY harnesses, and adds the canonical introductory short film.
Next: maintain useful public CI and owner-approved protection;
establish API/MSRV/package contracts; profile sustained graphics and build a platform matrix.
Avoid expanding graphics features before those remaining contracts improve. The phase sections below
preserve development history rather than promise an execution order. Their older
CI/Go statuses are historical and superseded by the public run linked above.

## Event delivery investigation

[Event Pressure Lab](docs/EVENT_PRESSURE_LAB.md), PR #18, isolates issue #15 at
Crossterm's consumption of a simultaneous signal/TTY readiness batch. Raw input,
standalone Crossterm, Context, syscall observation and a scratch token-retention
intervention separate this from graphical output delays and screen reconstruction.
[Upstream #1126](https://github.com/crossterm-rs/crossterm/issues/1126) carries the
minimal independent reproducer. **No production fix is shipped; #15 remains open.**
Next: evaluate a supported upstream repair, including zero-timeout behavior,
large reads, EOF/error handling and bounded fairness, then enable the currently
red collision-delivery acceptance. Local branch suite: 591 passed (226 unit + 365
integration), one known-red acceptance ignored. D6/D7/D8 remain separate programs. The lab's
finite output/latency observations are diagnostic evidence, not a long-session policy.

## Runtime architecture megaround

Branch `claude/runtime-architecture-megaround` / PR #19 turns three previously
implicit runtime contracts into explicit, tested, and *observable* ones:

- **#11 terminal ownership** — a process-global lease (Available/Owned/Restoring);
  a second owner errors with `AlreadyExists`; `restore()` is one-shot, reports its
  first error with best-effort completion, and releases the lease even on failure;
  Drop stays best-effort. Round II: panic restoration is owner-thread-scoped, so a
  recoverable non-owner worker panic no longer tears down the owner's terminal (a
  real bug, proven on a PTY then fixed); the restore-failure path (fd → /dev/full)
  and host-hook chaining are now tested. IMPLEMENTED + TESTED (7 PTY tests).
  **Not closed**: awaits PR #19 merge + final audit.
- **#10 trace retention** — measured (~40 B/tick, unbounded) then bounded:
  `TraceRetention {All (default), Bounded(cap), Disabled}` + `drain_trace` with
  honest `is_complete()`/`dropped_steps()`. Round II: the *beat* log is bounded
  too (a ping-pong story leaked ~44 MiB of beats at 1M ticks, invisible to the
  steps-only fix), `dropped_beats()` added, `Bounded(usize::MAX)` overflow fixed,
  and the resource inventory is documented
  ([`RESOURCE_OWNERSHIP.md`](docs/RESOURCE_OWNERSHIP.md)): Facts/Scene are
  caller-owned domains, not engine leaks. Default `All` = no behavior change.
  IMPLEMENTED + TESTED. **Not closed**: awaits PR #19 merge + final audit.
- **#15 crossterm input starvation** — CORROBORATED, and the naive drain fix is
  *proven to hang* on the blocking `VMIN=1` fd. Round II: the minimal Shape A fix
  is implemented and independently verified in an isolated crossterm 0.29.0 clone
  (stock reproduces the stall, the fix delivers both events with no hang), then
  rebased onto crossterm `master` and **filed upstream as
  [crossterm#1128](https://github.com/crossterm-rs/crossterm/pull/1128)** — not yet
  merged, **NOT vendored** ([`CROSSTERM_1126_FIX_ANALYSIS.md`](docs/CROSSTERM_1126_FIX_ANALYSIS.md)).
  **Still open** — LibGibson still builds on unpatched crossterm 0.29.0.

The [Runtime Observatory](docs/RUNTIME_OBSERVATORY.md) is now a live interactive
instrument (Million-Tick, Ownership-Duel, Restore-Failure, Endurance) plus the
deterministic `--dump` frames, rendering the contracts from real state. Full local
suite: **612 passed (236 unit + 376 integration)**, 0 failed, 1 known-red ignored,
on Rust 1.98.1; PR #19 public CI green. D6 (MSRV / API-stability / installable-package
contract) is now RESOLVED via the pre-1.0 release contract (PR #21) — declared+tested
MSRV 1.85, C ABI v1 policy, clean-room external consumers, and a publication-free
release preflight. **`v0.1.0` is now released on GitHub** (2026-09-25; tag →
`a3f1e29`, prerelease-flagged, Linux x86_64 SDK attached); ecosystem-registry
publication (crates.io / PyPI / Go module tag) stays deliberately deferred. Next:
track crossterm#1128 upstream (filed; awaiting maintainer review) toward a fixed
release LibGibson can adopt.

## Verification labels

- **IMPLEMENTED + TESTED** — the code exists and is covered by automated tests in `cargo test`.
- **PARTIALLY TESTED** — implemented, with a named facet that is not automatically verified.
- **UNVERIFIED** — present in source or assumed, but never compiled/executed in an attested environment.
- **PLANNED** — not implemented.

> Historical note: earlier revisions of this roadmap marked phases "Completed" and listed Go bindings as verified. Go was **UNVERIFIED** at those checkpoints. The public-readiness round now supplies local build/example evidence; historical entries below retain their original boundaries.

---

## Cinematic machine presentation — IMPLEMENTED + TESTED, EXPERIMENTAL demo-local

- [x] Default shot-directed machine from frame one; legacy flat/cyber retained.
- [x] Deterministic camera and exposure transitions, responsive focal framing,
  distinct subsystem architecture and depth-checked Braille structural rails.
- [x] Planner-positioned Acid actor, trace chase, feint paths, isolation rupture,
  mirror materialization, DISPLAY UI echo, distinct endings and scarred aftermath.
- [x] Three-row stable controls, uppercase shortcuts and numeric final actions;
  ordinary typed input and autonomous Crash preserved.
- [x] Shot/camera/raster replay, frozen 0/0/0, geometry and damage probes,
  real PTY shortcuts/full auto and seven-shot resize exercise.
- [x] Production-design research, release PTY frame inspection and stage matrix.
- [x] At the cinematic presentation checkpoint: **535 tests** (226 unit + 309 integration); strict local gates and binding
  smoke tests pass. Remote CI remains billing-blocked.
- [ ] Independent human aesthetic acceptance remains **UNVERIFIED**; screenshots
  and test metrics are not a substitute for the user's visual judgment.

See [research](docs/acid-vs-crash-cinematic-research.md) and
[validation/commands](docs/acid-vs-crash-cinematic-validation.md).

## Terminal software graphics — IMPLEMENTED + TESTED, EXPERIMENTAL Rust-only

- [x] Opaque RGB raster, software blending, half-block realization, Mono density,
  bounded shapes and dependency-free PPM inspection.
- [x] Filled triangle meshes, camera/frustum clipping, reciprocal-depth Z buffer,
  Lambert shading, fog, emissive terms and depth-tested paths.
- [x] Ordered bounded RasterFx, explicit feedback history and procedural fields.
- [x] Seven borderless FX Lab scenes, deterministic input/resize/freeze checks.
- [x] BattleGraph → shaded topology + influence field + trails; automatic dive,
  DISPLAY lattice, existing UI fragment, stable controls and ending reassembly.
- [x] Full semantic/visual replay; RGB counterfactuals; frozen 0/0/0 law;
  graphical counterplay and resize in real PTYs. Original flat goldens retained.
- [x] At the RGB substrate checkpoint: **515 tests** (226 unit + 289 integration), plus three explicit FX Lab
  generator tests. All required local gates and native binding smokes pass.
- [ ] Subjective “mistaken for an image protocol” acceptance is **UNVERIFIED**;
  visual quality has direct screenshot inspection, not an independent human panel.
- [ ] Sustained performance across terminal emulators, SSH and multiplexers is
  **PARTIALLY TESTED**. Optional SDF raymarching and general mesh/font loaders
  are not implemented; the triangle path is the hero renderer.

See [graphics evidence and exact commands](docs/acid-vs-crash-rgb-validation.md).

## Window into Crash's machine — IMPLEMENTED + TESTED

- [x] Crash fights by default; typed interventions remain available. `--manual`
  selects human defense; `--auto` retains automatic exit after resolution.
- [x] Deterministic 1.2s operator pauses after accepted actions, visible command
  receipts, persistent aftermath and exact replay of autonomous counterplay.
- [x] Foreground-only route strokes, thin Braille influence fronts and packet
  trails; presentation advances between 50ms world steps at a 60 FPS ceiling.
  Whole-panel jitter is reserved for near-complete display possession.
- [x] Five additional tests: default operator PTYs, aftermath replay, operator
  pacing/intervention, sub-quantum motion/replay, foreground route rendering.
  At that checkpoint: **469 tests** (226 unit + 243 integration).

See [spectator refinement evidence](docs/acid-vs-crash-spectator-validation.md).

## Living battlefield round — IMPLEMENTED + TESTED, EXPERIMENTAL Rust-only

- [x] Scoped SurfaceFx: rect, normalized wipes/radial/band, seeded noise; wide
  glyph, transparency, outside-cell preservation and local-damage tests.
- [x] Demo-local topology reducer with fixed-point influence, separate integrity,
  legal path traversal, telemetry loss, resource costs and cooldowns.
- [x] Deterministic scored Acid planner with personality, trace/isolation/decoy
  memory, legal pivots and repeat-decoy feints. State-based auto defender.
- [x] Broad Story acts consume semantic milestones; in-beat battles continue
  without tactical micro-beats or timer-authored ownership.
- [x] Full EncounterTrace replay includes graph, planner, resources, history,
  StoryDirector, mounts and realized scene. Shared-prefix counterfactuals change
  targets, legal routes, facts and screens.
- [x] Directed influence fronts, actual graph traffic and ghost trajectory,
  full-width climax composition, stable command island, aftermath quality/scars.
- [x] Eight new glyph/style goldens; 13 retained/refreshed Acid PTY cases; all 30
  other demo snapshots unchanged. Eight Acid PTY tests cover genuine adaptation,
  telemetry trade-offs, replay, auto completion and terminal restoration.
- [x] Local fmt, all-target/all-feature strict Clippy, **464 tests** (226 unit +
  238 integration), release, C/C++/Python and C/C++ ASan/UBSan smoke.
- [x] DESIGN §33 distinguishes exact semantic delta, affected footprint and wire
  cost without renaming existing APIs.
- [ ] Extended human playtesting and subjective cinematic impact remain
  **PARTIALLY TESTED**. Linux terminal/VT100 evidence is not universal portability.
- [ ] Go, Windows and broader emulator/multiplexer/SSH behavior are **UNVERIFIED**.
- [ ] No stable serialized encounter replay format; traces are in-memory.
- [ ] Remote Actions remain **BLOCKED / ENVIRONMENTAL** (billing, zero steps).

See [round II architecture, commands and evidence](docs/acid-vs-crash-round2-validation.md).

## Cinematic frontier — IMPLEMENTED + TESTED, EXPERIMENTAL Rust-only

- [x] Ordered entity `SurfaceFx` on arbitrary ordinary nodes; transparent scratch
  only when active. Glyph-safe style/scan/tear/scramble/dissolve and progressive
  StyleMask; removal restores the underlying node.
- [x] Additive displacement/jitter independent of legacy placement; persistent
  finite-period loops and overflow-safe timing.
- [x] In-beat Reactions with explicit event/action order, one transition per
  update, validation, exact replay and bundle clocks.
- [x] `acid_vs_crash`: coherent fictional machine, semantic ownership, deterministic
  adversary/auto defender, interactive counters, local branches/rejoin, display
  possession, stable command island and three endings. No real attack capability.
- [x] 13 new semantic PTY goldens; seven PTY interaction/capability cases;
  whole-renderer frames at 56x24, 80x24, 120x32, 160x40; live resize and input
  preservation; stage/branch replay and bounded damage checks.
- [x] FX Lab scene 20 demonstrates generic post-processing, additive motion and
  reactions without transitions.
- [x] Fixed natural clipping of positioned panels and stale blank cells on
  fullscreen resize. Existing 30 visual goldens remain unchanged.
- [x] Round I verification: fmt, all-target/all-feature clippy, **430 tests**
  (226 unit + 204 integration), release build, C/C++/Python smoke and ASan/UBSan.
- [ ] Subjective cinematic taste, extended human playtesting and terminals beyond
  the local Linux/VT100 evidence remain **PARTIALLY TESTED / UNVERIFIED**.
- [ ] Go remains **UNVERIFIED**: no toolchain installed.
- [ ] Remote CI remains **BLOCKED / ENVIRONMENTAL**: live check confirms billing
  rejection with zero executed steps. No automatic merge.

See [the evidence and command record](docs/acid-vs-crash-validation.md).

## Scene Algebra & Story Director Round — IMPLEMENTED (EXPERIMENTAL) + TESTED

This round stops hand-wiring visual effects to application state by introducing a
small deterministic Scene Algebra and Story Director.

- [x] **Bounded 2D line clipping** (Liang–Barsky) before Bresenham, in both
      canvases: huge finite / near-`i32`-extreme endpoints can no longer cause
      magnitude-proportional walks or overflow. Hostile clipping regression tests.
- [x] **Honest damage metrics**: `exact_changed_cell_count` (true semantic delta)
      alongside `affected_cell_count` (cells *addressed* by update semantics, may
      exceed the live area when rows are removed). Docs corrected.
- [x] **Projector parameter validation**: `Projector::new`/`is_valid` reject
      pathological parameters; no NaN reaches raster math.
- [x] **Scene Algebra** (`src/scene.rs`): `Scene`/`SceneEntity`/`SceneId`/`TagId`,
      `Effect` with `identity`, `sequence` (composition) and `parallel` (monoidal
      product), `Presentation`, `EffectBundle`, and the `Render : SCENE → UI`
      functor (`Scene::to_node`). Effects write presentation channels; they never
      mutate `Node`s.
- [x] **Story Director** (`src/story.rs`): `Facts`, `StoryEvent`, `Beat`,
      `Condition`, `StoryAction`, `StoryDirector`, `StoryTrace` + deterministic
      `Story::replay`. Branch/rejoin, mounted bundles, semantic (persistent) facts.
      Hardened in the merge-gate pass: **at most one transition per `update`**,
      **exact `(dt, events)` step replay**, duplicate beat/bundle rejection, and
      `Story::validate` reference checking. Scene entity labels are unique
      (`Scene::add` panics / `Scene::try_add` errors).
- [x] **Real replication effect** (`src/replication.rs`): bounded deterministic
      branching graph with freeze/neutralize; rabbit/cookie in the demo are a real
      entity, not a generic particle burst.
- [x] **`polished_agent` migration**: story-directed beats, permission *before*
      mutation, truthful approve/reject/cancel outcomes, focus actually routes
      input, overlays animated through Scene effects, `--stage=` fast starts.
- [x] **`hack_the_gibson` partial migration**: tactical branch via `StoryDirector`,
      Plague as persistent semantic state, rabbit/cookie real effect, shell
      commands mutate semantic scene state. The act timeline remains `Phase`-based.
- [x] **Docs truth pass** incl. a new DESIGN §37.

Integration tests: `tests/scene_algebra.rs` (functor through the renderer, bounded
damage, associativity, branch/rejoin, replay). Merge-gate hardening included the
one-arrow law, exact step replay and semantic-identity validation. Total:
**362 tests**.

---

## Phase 1: Core Engine & Minimal Vertical Slice — IMPLEMENTED + TESTED

- [x] Clean-room cell framebuffer architecture
- [x] Compact, stack-allocated grapheme cluster model (`CompactString`)
- [x] Unicode width measurement and wide glyph overwrite protection
- [x] Taffy Flexbox integration with custom text measurement
- [x] Declarative UI node tree (Box, Row, Column, Text, RichText, Border, Spinner, TextInput)
- [x] Differential diff engine with run coalescing and erase-to-end-of-line (`CSI K`)
- [x] Stateful minimal ANSI escape sequence compiler
- [x] Flagship Inline Mode with immutable-scrollback commit semantics
- [x] Fullscreen alternate-buffer mode reusing the same rendering pipeline
- [x] Frame scheduler with frame-budget throttling and telemetry metrics
- [x] Grapheme-aware text input component with navigation and bracketed paste
- [x] RAII terminal lifecycle guard and global panic hook restoration
- [x] Non-interactive / CI redirection detection and plain text degradation
- [x] Stable `extern "C"` ABI with opaque handles and panic containment
- [x] Real PTY integration testing with `portable-pty` (`pty_integration`, `pty_resize_torture`)

---

## Phase 1.5: Agent-Class Typography & Interactive Primitives — IMPLEMENTED + TESTED

- [x] **Chrome Primitives**: `Node::rule` (horizontal divider with optional title) and `Node::rail` (left-border callout).
- [x] **Typography & Hierarchy System**: `Span`, `Line`, `RichText`, and semantic `Theme::styles()` roles with zero raw SGR escape codes in components.
- [x] **Asynchronous Scrollback Insertion (`insert_before_live`)**: two named strategies — `InsertLineFastPath` (uses `CSI L`; no live repaint) and `RepaintFallback` (always correct; repaints and restores cursor). Proven directly in `whole_renderer_vt100`.
- [x] **Display-Width-Aware TextInput**: horizontal scrolling, wide CJK, and emoji display-width calculations.
- [x] **Right-Margin Autowrap Protection**: DECAWM `\x1b[?7l` disabling and right-boundary wide glyph clipping.
- [x] **Responsive Layout Sizing**: percentage width (`percent_width`), min/max dimensions, and per-side padding.
- [x] **Virtual Terminal Screen State Verification**: `vt100` parser automated tests verifying exact screen grids and cursor positions (`screen_state_vt100`, `whole_renderer_vt100`).
- [x] **Rapid Resize & Narrow Terminal Torture Tests**: bounded inline heights and valid cursor coordinates across cyclic resizing down to narrow widths. The **re-anchor path is PARTIALLY TESTED** — erase-from-cursor-down recovery is exercised, but exact absolute recovery is not (DSR unimplemented).
- [x] **Flagship `polished_agent` CLI Demo**: restrained, typography-driven agent interface with rule header, rail callouts, stable-height live plan, permission selector, persistent Unicode input, and zero-escape non-TTY redirection. `hack_the_gibson` is the maximalist twin with zero raw ANSI literals.

---

## Phase 1.75: Documentation Truth & Engine Hardening Round — IMPLEMENTED + TESTED

This round converted earlier over-strong claims into verified behavior and explicit gaps.

- [x] **Batched `TerminalTransaction`** *(this entry originally read "Atomic"; superseded — batching is not atomic I/O, and since RXIV Gate G3 the commit is `commit_counted`, a counted write loop + `flush` with partial-write recovery; see #254 and the Release Contract §9)*: one `write_all` + `flush` batching synchronized-update begin/end (`CSI ?2026 h/l`), private modes, cursor motion, diff bytes, final cursor placement, and visibility. Sync-update ownership removed from `AnsiCompiler`.
- [x] **Explicit Physical Anchor**: `AnchorState::{Invalid, Stable{cols,rows,live_height}}` plus last cursor position/visibility. Empty cell diffs still emit when cursor state changes. Geometry changes invalidate the anchor, discard the diff baseline, re-anchor, and increment `anchor_resyncs`. Tested in `whole_renderer_vt100` and the PTY resize probe.
- [x] **Two Insertion Strategies**: `InsertLineFastPath` and `RepaintFallback`, reported through `fast_insertions` / `insertion_repaints`. Universal zero-repaint is explicitly **not** claimed.
- [x] **Unicode Mutation Invariant**: `TextInputState` uses byte-range edits and re-derives the cursor grapheme from the complete resulting string. `cursor_grapheme <= grapheme_count` holds across combining accents, ZWJ emoji, skin-tone modifiers, and flags. Deterministic randomized edit fuzzing included. Single-line paste normalizes `\r\n`, `\r`, `\n` to a space.
- [x] **Structured Static Output**: `commit_text` / `commit_rich_text` / `commit_node` share the width-aware layout engine; control characters are neutralized at the cell model boundary; `commit_raw_ansi_unchecked` is the escape hatch; the ANSI stripper is documented as **not** a sanitizer.
- [x] **Language-Neutral Rich Text ABI**: opaque `gibson_line_t` / `gibson_rich_text_t` with span/align builders. **C, C++, Python: IMPLEMENTED + TESTED. Go: UNVERIFIED.**
- [x] **Metrics / Byte Accounting**: `frame_bytes`, `commit_bytes`, `insertion_bytes`, `control_bytes`, `total_terminal_bytes()`, plus `fast_insertions` / `insertion_repaints` / `anchor_resyncs`. `bytes_emitted()` deprecated in favor of `frame_bytes`.
- [x] **Scheduler / Runtime Model**: `DEFAULT_ANIMATION_INTERVAL = 80ms` and `Context::run_once(max_wait)` with input priority. Demos use `run_once` instead of `render() + sleep()`.
- [x] **Versioned C ABI**: `GIBSON_ABI_VERSION = 1`, `gibson_abi_version()`, `gibson_stats_init()`, dedicated `#[repr(C)]` `gibson_stats_t` with `struct_size` + `abi_version` + 14 `u64` fields. `gibson_get_stats` validates the version and refuses an undersized buffer (fixing a real 32-byte overflow). Enum-like inputs cross as validated raw `int32`.
- [x] **Hostile-Input Test Coverage**: invalid mode/border/color/wrap, null pointers, malformed UTF-8, wrong ABI version, undersized stats buffer, and non-finite layout floats.
- [x] **Verification Toolchain**: 100 tests (49 unit + 51 integration), clean `clippy -D warnings`, clean `fmt --check`, successful release build, and C/C++ examples clean under ASan + UBSan (LeakSanitizer disabled). Python `ctypes` example runs.

### Known gaps carried out of this round

- Go bindings **UNVERIFIED** (no toolchain).
- Windows / ConPTY **UNVERIFIED**; only Linux x86_64 exercised.
- tmux / screen / SSH matrix **UNVERIFIED**.
- Terminal capability negotiation **NOT implemented**; the `CSI L` fast-insertion assumption is not probed.
- Absolute cursor query (DSR) **NOT implemented**.
- Hard `SIGKILL` cannot be intercepted.
- Ctrl-C is a raw-mode key event in demos; no general signal-handling guarantee.
- No `cargo-fuzz` / AFL target yet.

---

## Phase 1.85: Compositor, Sub-cell Canvas & Determinism — IMPLEMENTED + TESTED

- **Safety split**: safe `insert_text_before_live` / `insert_rich_text_before_live` / `insert_node_before_live`; raw is explicitly `insert_raw_lines_before_live_unchecked`. `Renderer::commit` is now safe text (`commit_text`), fixing the old name-inverts-safety bug. (`tests/safety_api.rs`)
- **Exact wire metrics**: `TerminalTransaction::commit_counted` (named `commit` at the time) returns the exact byte count including the synchronized-update terminator; renderer metrics no longer undercount. (`src/transaction.rs`)
- **Layer compositor**: `Node::stack()` + explicit `Cell::transparent` + `Node::dim()` style-only veil; overlay removal leaves no ghosts; floating modals do not reflow. (`tests/compositor.rs`, `whole_renderer_vt100`)
- **Sub-cell canvases**: `BrailleCanvas`, `HalfBlockCanvas`, `braille_oscilloscope`; exact glyph/colour tests; bounded update cost. (`src/canvas.rs`, `tests/effects_perf.rs`)
- **Deterministic clock**: `TimeSource`/`FixedStepClock` + motion helpers; scripted frames are reproducible. (`src/clock.rs`)
- **Capability + color ladder**: `TerminalCapabilities`, tri-state `Capability`, `ColorDepth`, central quantization; the `CSI L` fast path requires explicit support. (`src/capability.rs`, `tests/capability_fallback.rs`)
- **Visual goldens**: deterministic PTY→vt100 screen snapshots under `tests/goldens/` with explicit regeneration. (`tests/visual_goldens.rs`)
- **Demos**: `polished_agent` gains a floating permission modal, dim veil, toast overlay and a Braille telemetry scope; `hack_the_gibson` gains a Braille virus-scan instrument and a CRT scanline overlay.
- **CI status**: the workflow now also runs the visual goldens and capability tests. Remote GitHub Actions is currently **blocked by account billing** (the job is refused before any step runs: "recent account payments have failed or your spending limit needs to be increased"). This is environmental, not a code failure; local verification is green.

## Phase 1.9: Scene/Effects Substrate — IMPLEMENTED + TESTED

- **Positioned layers** (`Node::offset`) with clip-aware leading-edge rendering. (`tests/scene.rs`)
- **Camera viewports** (`Node::viewport`, `ViewportState`). (`tests/scene.rs`)
- **Raster embedding** (`Node::raster`/`Node::surface`, `blit_transparent_clipped`). (Rust-only, no C ABI yet.)
- **Vector primitives** on `BrailleCanvas` (rect/circle/ellipse/polygon).
- **3D wireframe projector** (`geom`: Vec3/Transform3/Mesh/Projector, near-plane clip). (`src/geom.rs`)
- **Particles** (seeded deterministic system). (`src/particles.rs`)
- **Procedural fields** (plasma/interference/heat). (`src/field.rs`)
- **Text transitions + safe glitch** (grapheme-safe; content-only). (`src/transition.rs`, `src/glitch.rs`)
- **Damage inspection** (`SurfaceDiff::dirty_cells`, `Context::last_dirty_cells`) powering live damage maps.
- **Demos**: `hack_the_gibson` rotating wireframe/plasma/particles/glitch/damage map; `polished_agent` modal shadow + transcript camera; **new `examples/fx_lab.rs`** gallery.
- **Tests**: bounded effect damage, resize-during-wireframe, deterministic goldens incl. `fx_lab`. 233 tests total.
- **Remote CI remains BLOCKED / ENVIRONMENTAL** (GitHub account billing); local verification green.

## Phase 1.10: Correctness Hardening + Interactive Demos — IMPLEMENTED + TESTED

- **Near-plane clipping made consistent**: inclusive `depth >= near` predicate shared by `project`/`clip_near`; crossings no longer disappear. Decisive tests. (`src/geom.rs`)
- **Wide-glyph clip containment**: clipping wins; no continuation leaks past any clip rectangle. Regression tests for raster nodes, viewports and positioned layers. (`src/surface.rs`, `tests/scene.rs`)
- **Logical damage model**: runs ∪ erase-to-EOL ∪ cleared rows, separate from wire cost. (`src/diff.rs`, `src/renderer.rs`, `tests/effects_perf.rs`)
- **TextInput cursor policy**: the placeholder stays intact; the software cursor highlights an existing glyph rather than blanking it. (`src/painter.rs`)
- **Particle API truth**: radial vs life-variance vs directional bursts. (`src/particles.rs`)
- **Mono field ordered dithering** (4×4 Bayer). (`src/field.rs`)
- **Minimal focus ring** + `PageUp`/`PageDown` keys. (`src/focus.rs`, `src/input.rs`)
- **Demos**: `polished_agent` is **inline by default** (real scrollback + mutable live foreground), with a richer plan (failure/recovery), scrollable code viewport and a completion summary; `hack_the_gibson` is an act-based *Hackers* (1995) homage (Gibson data city, Plague, Da Vinci, broadcast, Grand Central attack, rooftop pool, CRASH AND BURN) with a real root shell. `fx_lab` adds regression scenes and `--debug-damage`.
- **Tests**: 291 total (was 233), incl. interactive PTY tests (`tests/pty_demos.rs`) and expanded visual goldens.
- **Remote CI remains BLOCKED / ENVIRONMENTAL** (GitHub account billing); local verification green.

## Phase 2: Input Protocols & Interaction Enhancements — PARTIAL

- [x] **Minimal focus ring** (`FocusId`/`FocusRing`, Tab/Shift-Tab, modal capture/restore) — implemented; a full hierarchical focus tree and event bubbling remain planned.

- [ ] **Kitty Keyboard Protocol**: progressive enhancement for disambiguated escape keys, key release events, and modifier combinations.
- [ ] **Focus Management Tree**: hierarchical focus tree with Tab / Shift-Tab cycling and focus restoration.
- [ ] **Event Bubbling and Capture**: structured event dispatch pipeline allowing parent containers to intercept or bubble user events.
- [ ] **Mouse Tracking**: optional SGR mouse reporting (`CSI ? 1006 h`) for click-to-focus, scroll wheel handling, and selection.
- [ ] **OSC 8 Terminal Hyperlinks**: embedded clickable URLs in Text nodes with fallback plain-text formatting.

---

## Phase 3: Advanced Layout & Rich Components — PLANNED

- [ ] **Incremental Layout Caching**: cache Taffy layout subtrees across frames when node contents are unmodified.
- [ ] **Viewport Scrollbar Widgets**: `Node::viewport` and `ViewportState` already provide tested clipping/pan/page state; integrated scrollbar widgets and virtualized containers remain planned.
- [ ] **Virtualization Engine**: virtual list and table rendering supporting very large datasets without memory pressure.
- [ ] **Rich Component Library**:
  - Tables with auto-sizing columns and alignment.
  - Progress bars with smooth Unicode fraction characters (`▏▎▍▌▋▊▉█`).
  - Tree views with expandable/collapsible nodes.
  - Tab headers and segmented controls.
- [ ] **Mathematical typesetting (v0.8→v1.0, #334; v0.8 feasibility deferred to >= v0.9, see "Not in v0.8.0" above):** genuine font-aware 2D equation layout and display/inline math nodes, with verified image transport and honest lower-fidelity terminal fallback; see [math roadmap](docs/MATH_TYPESETTING_ROADMAP.md). Not yet implemented.
- [ ] **Markdown and Syntax Highlighting**: streaming Markdown parser with Syntect or Tree-sitter token colorization.

---

## Phase 4: Styling, Themes, and Accessibility — PLANNED

- [ ] **Extensible Theme Definitions**: `Theme` and TrueColor/ANSI256/ANSI16/Mono fallback already exist and are tested; a configurable theme schema remains planned. No CSS system is required.
- [ ] **Terminal Capability Negotiation**: automatic detection via Primary and Secondary Device Attributes (`CSI c`, `CSI > c`) for synchronized output, color depth, and graphics protocols. This also lets the engine choose the insertion strategy from measured capability rather than assumption.
- [ ] **DSR Absolute Anchoring**: query the cursor position (`CSI 6 n`) to re-anchor exactly after resize/reflow instead of the current best-effort relative rebuild.
- [ ] **Accessibility (A11y)**: screen reader annotations, semantic headings, and ARIA-like terminal roles for assistive technology.

---

## Phase 5: Protocol Extensions & Hardening — PLANNED

- [ ] **Terminal Graphics Protocols**: inline image rendering via Kitty graphics protocol, iTerm2 inline images, and Sixel graphics. A qualified pixel path is a prerequisite for the paper-fidelity tier of [math typesetting](docs/MATH_TYPESETTING_ROADMAP.md); an enum reporting Unknown is not proof of support. *Progress 2026-11-22:* v0.9.0 adds the pure probe decision layer (#437), the experimental kitty placeholder route (#438: byte builders, placeholder cells, an id cache, a route gate and `ui::pixel_image`) and its per-frame plan (#442). All of it produces bytes and `Surface`s only: nothing is wired into the renderer, `Context` or the session, and no graphics escape sequence is written to a terminal, so no live graphics transport has shipped and this stays open. Still to come: the renderer hook, panic-hook cleanup, session wiring and a real-terminal gate.
- [ ] **Windows ConPTY Torture Testing**: extended automated testing under the Windows Console API and ConPTY.
- [ ] **Multiplexer & Remote Shell Hardening**: specialized test matrix for tmux, screen, and SSH connections over high-latency networks.
- [ ] **Property & Fuzz Testing**: `cargo-fuzz` / AFL suite exercising arbitrary Unicode sequences, arbitrary terminal byte streams, invalid ANSI input, and rapid terminal resizes.
- [x] **Executable Foreign Binding CI**: C/C++/Python/ASan and Go jobs are prepared with corrected native paths, fresh native builds, least privilege and timeouts. Local Go smoke passes. All five public-main jobs now pass; see the state audit for the exact run and remaining coverage limits.


---

## Research pressure test — Agent-native dynamic interfaces (NON-BINDING)

This docs-only, **NON-BINDING / PRESSURE TEST ONLY / NO NEW CORE COMMITMENT**
dossier records three external pressure tests for the public API. It preserves
original research tip `bc4d1ce748ffa67121104ac39d960ba4a82736d3` and refreshes its
baseline to the green PR #14 merge, `e5ede0a4ab8ff52caa567ee10d45824e42c1ebc6`:

- manga/comic sequential-art presentation grammar;
- semantic meme reaction layer;
- agent-generated temporary interactive instruments.

These are **not planned LibGibson products** and should not be implemented as core widget families. They exist to test a broader architectural claim: common professional dynamic graphics should be easy, while unanticipated visual ideas should remain possible through safe public lower layers (`Node`, `Scene`, `Surface`, `RgbRaster`, generic geometry/effects) rather than renderer forks or raw ANSI.

Core promotion is earned only by repeated generic pressure, a correctness boundary, or a missing minimal primitive. Harness-specific vocabulary stays external.

The flagship's ordinary Node mini-UIs mounted on projected city facades are
**CORROBORATING EVIDENCE** for rendering composition without building-specific
core widgets. They do not solve the predicted **G1 stable interaction identity /
event routing** pressure for arbitrary runtime-created objects. Pin the initial
external lab to the merged baseline, record first-contact friction, reconcile it,
and promote nothing by default. The final API/helper freeze precedes fresh
holdout selection; examples already named in the dossier are ineligible holdouts.

Research dossier:

- [Agent-native dynamic UI research program](docs/research/AGENT_NATIVE_DYNAMIC_UI_RESEARCH_PROGRAM_2026-09-24.md)
- [LibGibson expressivity/API audit](docs/research/LIBGIBSON_EXPRESSIVITY_API_AUDIT_2026-09-24.md)
- [Experiment and acceptance plan](docs/research/AGENT_NATIVE_UI_EXPERIMENT_PLAN_2026-09-24.md)
- [Zero-context handoff](docs/research/AGENT_NATIVE_UI_ZERO_CONTEXT_HANDOFF_2026-09-24.md)

This first campaign is now **COMPLETE within its recorded scope**: the three
planned consumers and Foldroom/Cuebox/Weavebench holdouts used an unchanged frozen
public API. No core promotion was justified. See the [results and claim limits](docs/research/AGENT_NATIVE_UI_CAMPAIGN_RESULTS_2026-09-24.md).
The original plan above remains provenance, not an unstarted feature promise.
Failed consumer attempts and selection exclusions remain visible; broader ease,
human usability and universality remain unverified.
D6/D7/D8 and issue #15 remain separate engineering debt, not scope for this campaign.

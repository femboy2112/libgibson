<div align="center">

<img src="docs/assets/libgibson-intro-finale.png" alt="LibGibson intro finale — the &quot;libGibson&quot; wordmark over a network Earth with a &quot;HACK THE PLANET!&quot; end card, rendered entirely in Unicode cells and terminal colour" width="820">

# LibGibson

**Treat a terminal like a small character-cell framebuffer.**

A cell-framebuffer terminal UI engine with native scrollback / live-region
semantics — plus experimental compositional animation, software graphics, and
procedural audio.

[![release](https://img.shields.io/github/v/release/femboy2112/libgibson?include_prereleases&sort=semver&label=release&color=8a2be2)](https://github.com/femboy2112/libgibson/releases/latest)
[![CI](https://img.shields.io/github/actions/workflow/status/femboy2112/libgibson/ci.yml?branch=main&label=CI)](https://github.com/femboy2112/libgibson/actions/workflows/ci.yml)
[![MSRV](https://img.shields.io/badge/MSRV-Rust%201.85-orange)](docs/RELEASE_CONTRACT.md)
[![license](https://img.shields.io/badge/license-MIT%20OR%20Apache--2.0-blue)](#license)

</div>

> **Current release: [v0.9.2 — clear SIGKILL 2](https://github.com/femboy2112/libgibson/releases/tag/v0.9.2)**
> (2026-11-27, tag `v0.9.2` → `main` `dd1bac0`; the Go module tag `bindings/go/v0.9.2` names the
> same commit). v0.9.2 is a patch that adds the experimental `stage::motion` module (#461):
> `FrameSequence`, `LayerSlots`, `CueSchedule` and a hidden-quiescence contract test, plus the
> `stage_motion_kit` example. It is additive and Rust-only, and no existing API or default
> changes. v0.9.1 (tag → `57e9abc`) was a patch that added the Settings form primitives (#433):
> `ui::toggle`, `ui::form_row`, `Element::error` and `Element::hint`. v0.9.0 (tag → `e17abef`) was a minor with no breaking changes to stable-tier APIs; the experimental
> `ui::Key` is now `#[non_exhaustive]` (it adds `Key::Scoped`). One Rust default changes: F1 to F12
> are delivered as `KeyCode::F(n)` (#446); the C ABI still skips them. Everything else is opt-in:
> the cell encoders (#436), the capability probe (#437), transitions (#434), the kitty placeholder
> route (#438, #442), `toast_lane` (#443), `measure_wrapped` (#448), and the reserved-top inline
> anchor plus hidden fullscreen cursor home (#452, with the #453 blank-scrollback fix). The C ABI
> is unchanged (v1, 67 symbols) and MSRV stays 1.85. v0.8.1 was a patch with no library behavior
> change: the only `src/` change was rustdoc on `Element::overlay`. Its native SDK binaries no
> longer embed build-host paths (#429), and the inline popup recipe is documented (#427) and pinned
> by a regression test (#431). v0.8.0 was a minor: the experimental `Compiled::geometry_paths` field breaks literal `Compiled { .. }`
> constructors, and the experimental Standard/Blades typed `on_press` behavior changes. It added the
> Rust-only `TerminalSession::try_terminal_size`, a fallible size read for consent gates (#425),
> fixed #312, a shifted key in the screen-switch window (#421), and ported layout to taffy 0.15.1
> with byte-identical geometry. It also added the opt-in
> `Context::set_inline_resize_bottom_reservation` (#416) and `set_inline_history_chunking` (#417).
> The C ABI is unchanged (v1, 67 symbols). v0.7.3 added the opt-in
> `InlineResizePolicy::ReclaimLiveRows` (#403). v0.7.2 fixed wrapped-text min-content in CORE
> layout (#391) and promoted the `raster` RGBA compositing subset (`Rgba`, `RgbaRaster`,
> `composite_over`, `flatten`) to CORE
> ([decision 0005](docs/decisions/0005-raster-rgba-core-promotion.md)). v0.7.1 promoted the RGB
> subset ([decision 0003](docs/decisions/0003-raster-rgb-core-promotion.md)) and was the first
> release with a [name](docs/decisions/0004-release-naming.md).
>
> Since v0.7.0, the first qualified 0.7 release, the 0.7 line adds:
> - a terminal lease on Linux;
> - recovery after a caught owner-thread panic;
> - C ABI 59 → 67 symbols, all additive (`GIBSON_ABI_VERSION` stays 1);
> - C++, Python and Go wrapper parity for headless use;
> - an API freeze with every public module tiered.
>
> Linux x86_64. A native SDK archive and the Python wheel/sdist are attached to the release.
> LibGibson is distributed as **GitHub source + that SDK**. It is *not* on crates.io, PyPI, or the
> Go module proxy. See the [changelog](CHANGELOG.md), including its behaviour change for
> `TerminalSession`/`Context` calls after `restore()`, and the [install options](#install--use)
> below.
>
> v0.6.0 (2026-11-08, maintenance branch `release/v0.6.0-rc`, tag → `492d0fe`) is the prior
> release, and v0.7.0-alpha.1 through alpha.6 were consumer prereleases from `main`. v0.7.0 adds
> the bounded C capture drain (`gibson_take_rendered_output`, `gibson_clear_rendered_output`) that
> 0.6.0 lacked ([#297](https://github.com/femboy2112/libgibson/issues/297)).

> **1.0 — CORE surface frozen.** Linux x86_64 is the supported platform. The core
> engine is implemented and tested; Scene, Story, software graphics, and audio /
> HumanMusic are experimental, Rust-only APIs. *Capability is not an API-stability promise* — see
> [status & support](#status--support).

---

## Gibson World — proposed 2.0 native GUI horizon

The [Gibson World architecture](docs/GIBSON_WORLD_2_0_SPEC.md), [implementation gates](docs/GIBSON_WORLD_2_0_EXECUTION.md) and [coordinator handoff](handoffs/GIBSON_WORLD_2_0_COORDINATOR_HANDOFF.md) describe a **future, optional native-window/GPU presentation layer** built from the existing semantic Experience and Stage contracts. A window becomes a viewport onto one application-owned semantic world; terminal and native projections preserve essential status and typed actions without conflating visuals with host permissions. **Design only:** no native GUI implementation, new release version or desktop-control capability is claimed.

## Why LibGibson

Traditional terminal libraries force a choice: take over the whole screen with an
alternate buffer (destroying the user's scrollback), or sprinkle `println!` and ANSI
helpers that corrupt the display the moment output arrives asynchronously.

LibGibson refuses the choice. It treats the terminal as a **2D logical cell
framebuffer** with a strict architectural split between **mutable live interactive
state** and **immutable terminal scrollback history**:

```
┌─────────────────────────────────────────────────────────────┐
│ COMMITTED TERMINAL SCROLLBACK                                │
│ Immutable from the engine's perspective                     │
│   prior tool output · finalized messages · past commands    │
├─────────────────────────────────────────────────────────────┤
│ LIVE MUTABLE REGION                                         │
│   spinners/status · streaming tokens · menus & modals       │
│   grapheme-aware text input                                  │
│   → differential framebuffer rendering + explicit anchor    │
└─────────────────────────────────────────────────────────────┘
```

When live content is finalized you call `ctx.commit_text(...)` (aliased
`ctx.commit(...)`): the committed lines transition permanently into the terminal's
**native** scrollback and are purged from the live framebuffer. The payoff:

> Repainting a 3-line live prompt costs the same whether there are 10 lines or
> 100,000 lines behind it. **Live-region cost is independent of transcript size.**

The rendering path is a clean vertical pipeline — one batched terminal transaction per
frame, with an explicit physical **anchor**: the renderer's tracked belief about where its
live region actually is. The transaction is **not atomic** I/O: a write can fail after a
prefix of the frame has reached the terminal, and nothing can un-send it. The renderer
counts the bytes it delivered — a failure that sent none is retried in place; after a torn
prefix or a failed flush, `Renderer::physical_state_uncertain()` reports it and the next
frame re-establishes the screen (fullscreen repaints exactly; inline abandons the torn
region to scrollback). See the [Release Contract](docs/RELEASE_CONTRACT.md) §9.

```
  UI tree (declarative Node hierarchy)
      │  Layout (Taffy Flexbox, integer cells)
      ▼  Surface (grapheme-aware 2D cell framebuffer)
  Diff (previous vs next frame, per cell)
      │  AnsiCompiler (stateful minimal patch stream)
      ▼  TerminalTransaction (sync-update + cursor motion + diff bytes,
  Terminal      one counted write + flush) ← anchored by Renderer::AnchorState
```

An unchanged framebuffer does **not** mean "nothing to emit": a cursor move or a
visibility change is physical truth and is still written.

## Feature highlights

The core engine is **implemented and tested on Linux x86_64**. A few of the load-bearing pieces:

- **Grapheme-aware cell model** — Unicode clusters, CJK width, combining marks, emoji,
  with wide-glyph overwrite protection.
- **Differential ANSI rendering** — minimal per-cell diff, contiguous-run batching,
  and one batched `TerminalTransaction` per frame with synchronized-update framing (a
  presentation request, not atomic I/O; a torn write is detected and recovered).
- **Scrollback insertion without repaint** — `CSI L` fast path to insert history above
  a live region, with an always-correct repaint fallback.
- **Flexbox layout** (Taffy) — rows/columns, constraints, padding, gaps, alignment,
  word wrapping, plus a layer compositor with explicit cell transparency.
- **Sub-cell graphics** — `BrailleCanvas` (2×4) and `HalfBlockCanvas` (1×2 RGB) with
  Bresenham lines and bounded clipping; **no image protocol required**.
- **Sub-cell glyph realization** — one 2×4 mask realized down a portability ladder
  (`Braille → HalfBlock → Block → ASCII`), because glyph *realization* is a separate
  axis from terminal *protocol* (the Linux VT proves it). See [`docs/GLYPHS.md`](docs/GLYPHS.md).
- **Capability & colour ladder** — `TrueColor → ANSI256 → ANSI16 → Mono` degrade
  through one central quantizer.
- **Safe terminal lifecycle** — an RAII guard + owner-thread panic hook restore raw
  mode, cursor, alt-buffer, and bracketed paste on exit, error, and panic.
- **Versioned C ABI** — `GIBSON_ABI_VERSION = 1`, ELF SONAME `libgibson.so.1`,
  validated inputs, with C / C++ / Python / Go wrappers.
- **Experimental, Rust-only** — Scene algebra (`Render : SCENE → UI` functor), a Story
  director with deterministic replay, a software-graphics FX substrate, and
  [`gibson::ui`](docs/UI_LAYER.md): semantic components, three design skins, typed
  interaction and finite motion, lowering to ordinary Nodes. The UI layer is an
  experimental, Rust-only API introduced in v0.2.0.
- **Experimental audio & HumanMusic** (Rust-only, new in v0.4.0) — semantic procedural
  composition, checked `BAND` performances, three sonic worlds, deterministic synthesis,
  and cover generation with selectable identity fidelity. All music is synthesized; no
  audio is exposed through the C ABI, and the terminal engine does not depend on it. See
  [`docs/HUMAN_MUSIC_ARCHITECTURE.md`](docs/HUMAN_MUSIC_ARCHITECTURE.md).
- **Experimental interactive instruments** (Rust-only, new in v0.5.0) — spatial
  input with a painted-frame hit-map, reversible edit sessions and drag gestures,
  `gibson::plot` observable geometry and a domain-neutral field view, bounded
  frame/command transport with Python<->Rust wire conformance, and the runnable
  `instrument_workbench` and `scope_editor` demos. Not exposed through the C, C++,
  Python or Go wrappers; C ABI stays version 1, MSRV stays 1.85. One Rust source-break:
  `gibson::Node` gained a public `tag: Option<u32>` field (see [changelog](CHANGELOG.md)).
  The cinematic finale `examples/libgibson_intro_reaction` is an example only and ships
  no third-party media; the instrument-driven film is deferred to 0.6.0.

📖 **Full tested-feature catalog: [`docs/FEATURES.md`](docs/FEATURES.md).**

## The flagship demo

A 72-second terminal short film that turns a live agent harness into a wireframe city
of information and pulls back to Earth:

```sh
cargo run --release --example libgibson_intro -- --auto --color=truecolor
```

By default it opens with a **first-contact prologue**: an ordinary terminal boots a
credible (explicitly *simulated*) agent harness into immutable scrollback, that
information visibly *acquires structure* as a live LibGibson region attaches, and the
completed pose **match-cuts** into the fullscreen film at its existing `t = 0`. The
boot log stays in scrollback after the film exits. `--no-prologue` (or
`--stage`/`--at`/`--dump`) enters the film directly. It is a local simulation drawn in
Unicode and terminal colour — no image protocol. The hero image above is a real frame
of this film ([how it was captured](docs/assets/README.md)).

[Film structure, controls, and engineering notes →](docs/INTRODUCTORY_CINEMA.md)

## Install & use

LibGibson ships as **GitHub source plus a native SDK archive** on the
[release](https://github.com/femboy2112/libgibson/releases/tag/v0.9.2). It is not
published to any package registry.

### Rust

Not on crates.io — depend on the tagged GitHub source. The package is `libgibson`; the
crate you `use` is `gibson`:

```toml
[dependencies]
libgibson = { git = "https://github.com/femboy2112/libgibson", tag = "v0.9.2" }
```

```rust
use gibson::cell::{Line, RichText, Span, Style, Theme};
use gibson::context::Context;
use gibson::node::Node;
use std::time::Duration;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut ctx = Context::inline()?;
    let styles = Theme::default().styles();

    // Commit structured history (width-aware, control-safe) into real scrollback.
    ctx.commit_text("[system] Session initialized.")?;
    ctx.commit_rich_text(&RichText::new().line(
        Line::new()
            .span(Span::styled("status ", styles.muted))
            .span(Span::styled("ready", styles.success)),
    ))?;

    // Declarative live UI.
    ctx.set_root(Node::col().child(Node::text("Active task execution", Style::default())));

    // One runtime step: wait for input up to the frame deadline, render if due.
    let _event = ctx.run_once(Duration::from_millis(100))?;

    ctx.commit_text("[task] Completed successfully.")?;
    ctx.restore()?;
    Ok(())
}
```

For a full loop, call `ctx.run_once(max_wait)` repeatedly — input wakes it immediately;
animation is throttled by `ctx.animation_interval()`.

### Native SDK (C / C++ / Python / Go)

For a short Python walkthrough using the released SDK, see
[`docs/FIRST_FIVE_MINUTES.md`](docs/FIRST_FIVE_MINUTES.md). For five executable
headless starters and a staged-artifact smoke check, see
[`onboarding/README.md`](onboarding/README.md).

The release attaches `libgibson-0.9.2-linux-x86_64.tar.gz` (with a `.sha256`): headers,
`libgibson.a`, the versioned shared object (`libgibson.so.1` + a `libgibson.so` dev
symlink), and a relocatable `pkg-config` file.

```bash
sha256sum -c libgibson-0.9.2-linux-x86_64.tar.gz.sha256
tar -xzf libgibson-0.9.2-linux-x86_64.tar.gz          # -> ./libgibson-0.9.2-linux-x86_64/
export PKG_CONFIG_PATH="$PWD/libgibson-0.9.2-linux-x86_64/lib/pkgconfig:$PKG_CONFIG_PATH"

cc app.c $(pkg-config --cflags --libs libgibson) -o app   # C consumer
```

```c
#include "gibson.h"
int main(void) {
    gibson_context_t *ctx = NULL;
    gibson_create_context(GIBSON_MODE_INLINE, &ctx);
    gibson_commit_text(ctx, "Hello from C FFI");
    gibson_node_t *root = NULL; gibson_node_box_col(&root);
    gibson_node_t *text = NULL;
    gibson_node_text("Live node", NULL, GIBSON_WRAP_WORD, &text);
    gibson_node_add_child(root, text);
    gibson_set_root_node(ctx, root);
    gibson_render(ctx);
    gibson_destroy_context(ctx);
    return 0;
}
```

- **C++** — `#include "gibson.hpp"`; `gibson::Context` is an RAII wrapper that verifies
  the loaded ABI on construction.
- **Python** — a `ctypes` wrapper that loads a **separately installed** native
  LibGibson. Not on PyPI; the release attaches the built wheel and sdist as
  clearly-marked wrapper packages (`*-py3-none-any.whl`, `*-python-sdist.tar.gz`).
  See [`bindings/python/README.md`](bindings/python/README.md).
- **Go** — a cgo module that consumes the same SDK via `#cgo pkg-config: libgibson`. Not
  on the Go module proxy. See [`bindings/go/README.md`](bindings/go/README.md).

> These wrappers expose the established UI/output subset of the C ABI. Scene/Story,
> software graphics, and audio/HumanMusic are Rust-only.

**Verify an installed SDK (development checkout).** `scripts/dev/sdk_forcing_consumer.sh` builds
the library, stages the SDK into a temporary prefix **outside** the checkout, and compiles
[`bindings/sdk_forcing/doom_forcing_consumer.c`](bindings/sdk_forcing/doom_forcing_consumer.c)
against it with nothing but `pkg-config` — a 240-frame bulk-readback loop that self-checks bulk ==
single-cell readback, a mid-session colour-depth restyle, long-glyph recovery and ANSI output, and
exits nonzero on any violation. CI and the release cleanroom run it. Its scope (output/readback
only; a headless context has no input; no pixel raster) is mapped in
[`docs/SDK_DOOM_HORIZON.md`](docs/SDK_DOOM_HORIZON.md).

## Try the demos

```bash
# ── Start here ───────────────────────────────────────────────
cargo run --release --example libgibson_intro -- --auto --color=truecolor  # the short film
cargo run --example polished_agent -- --auto        # restrained flagship product demo
cargo run --example glyph_capability_lab            # the glyph-realization axis, visually
cargo run --example ui_quickstart                   # experimental semantic UI (this branch)
cargo run --example skin_gallery -- --skin=vapor95  # one semantic view, three design grammars
cargo run --example ui_showcase -- --skin=black-ice # operations workspace + deterministic motion/profile probes

# ── Go deeper ────────────────────────────────────────────────
cargo run --release --example acid_vs_crash         # maximalist RGB cinematic (release build!)
cargo run --release --example fx_lab -- --scene=filled-3d --truecolor   # developer FX gallery
cargo run --example hack_the_gibson                 # a *Hackers* (1995) homage on the same primitives
cargo run --release --example human_music_lab      # HumanMusic: one song, three worlds -> WAVs + receipts

# ── Diagnostics ──────────────────────────────────────────────
cargo run --release --example runtime_observatory -- --help   # runtime-contract instrument
cargo run --release --example event_pressure_lab -- --auto    # PTY input/resize/pressure trace
cargo run --example resize_test_app                 # interactive anchor / re-anchor exercise
```

Most demos accept `--auto`/`--deterministic`/`--freeze-at=<frame>`, capability overrides
(`--truecolor`/`--ansi256`/`--ansi16`/`--mono`, `--no-color`), and theme proofs
(`--light`/`--dark`). `acid_vs_crash` is a shot-directed offline short film viewed from
one machine — simulated semantic commands only, no networking, exploitation, or host
shell. The RGB spectacle wants a `--release` build. Everything is Unicode plus ordinary
foreground/background colour: **no Kitty, Sixel, images, or video.**

Deep dives: [introductory cinema](docs/INTRODUCTORY_CINEMA.md) ·
[acid_vs_crash validation](docs/acid-vs-crash-cinematic-validation.md) ·
[Runtime Observatory](docs/RUNTIME_OBSERVATORY.md) ·
[Event Pressure Lab](docs/EVENT_PRESSURE_LAB.md).

## Status & support

Core engine behaviour is **IMPLEMENTED + TESTED on Linux x86_64 only**. The v0.4.0
`cargo test` suite passes **1,522 tests** (18 ignored: the #15 acceptance, plus
HumanMusic's one-time holdouts, fuzz sweeps and listening devices, which run explicitly);
`cargo clippy --all-targets --all-features -D warnings`, `cargo fmt --check`, and
`cargo build --release` are clean.
C/C++ examples run under ASan + UBSan (LSan disabled); the Python `ctypes` example runs;
the Go bindings pass local + public Linux build/vet/example smoke (no Go unit tests
exist). Public CI exercises Rust, MSRV 1.85, C/C++/Python, native sanitizers, PTYs, and
Go — see the [exact evidence and limits](docs/STATE_OF_LIBGIBSON.md#executed-public-ci-evidence).
Experimental UI branch checks are recorded [separately](docs/UI_LAYER_VALIDATION.md).

**Not verified / not implemented:** Windows / ConPTY · macOS · tmux / screen / SSH · a
broad terminal matrix (xterm, Alacritty, Kitty, WezTerm, iTerm2, …) · terminal
capability *negotiation* (the `CSI L` fast path is assumed, not probed; the repaint
fallback is always correct) · absolute DSR cursor anchoring (resize re-anchor is a
best-effort erase-and-rebuild). A hard `SIGKILL` cannot be intercepted by any userland
process.

### Known limitation

Under a resize / input-readiness collision in crossterm 0.29, a key can be briefly
queued until a later key releases it ([issue #15](https://github.com/femboy2112/libgibson/issues/15)).
The upstream fix is filed as [crossterm#1128](https://github.com/crossterm-rs/crossterm/pull/1128)
and is **not** vendored. This is documented, not a claim of lossless delivery under that
collision; the event-pressure acceptance test that targets it is intentionally ignored
and still fails when run.

*Update 2026-11-07:* on `main` (0.7.0-dev), LibGibson reads a Unix controlling terminal
through its own source ([#282](https://github.com/femboy2112/libgibson/pull/282), merge
`04c0ad2`), which takes the key and the resize together; there the acceptance test is enabled.
The limitation above still holds for v0.5.0 and the never-tagged 0.6.0 source baseline at `9a899e1`
(the v0.6.0 release carries a reviewed backport of the #269/#15 fix), for input read
through crossterm's Unix reader (on Unix with no latched controlling terminal), and for
applications that call that reader directly. Windows reads input through a different crossterm
backend and is untested for this defect. crossterm#1128 is unmerged; crates.io is still at 0.29.0.

## Documentation

**Start here** · this README → [`docs/FEATURES.md`](docs/FEATURES.md) (what it does) →
[`docs/STATE_OF_LIBGIBSON.md`](docs/STATE_OF_LIBGIBSON.md) (architecture, core vs
experimental, blockers, priorities).

| User-facing | Engineering / release | Experimental & research |
|---|---|---|
| [FEATURES](docs/FEATURES.md) | [RELEASE_CONTRACT](docs/RELEASE_CONTRACT.md) | [DESIGN](DESIGN.md) |
| [GLYPHS](docs/GLYPHS.md) | [RELEASING](docs/RELEASING.md) | [INTRODUCTORY_CINEMA](docs/INTRODUCTORY_CINEMA.md) |
| [CHANGELOG](CHANGELOG.md) | [ROADMAP](ROADMAP.md) | [RUNTIME_OBSERVATORY](docs/RUNTIME_OBSERVATORY.md) |
| [SECURITY](SECURITY.md) | [VALIDATION_INDEX](docs/VALIDATION_INDEX.md) | [EVENT_PRESSURE_LAB](docs/EVENT_PRESSURE_LAB.md) |
| [STATE_OF_LIBGIBSON](docs/STATE_OF_LIBGIBSON.md) | [third-party licenses](LICENSES-THIRD-PARTY.md) | [expressivity campaign](docs/research/AGENT_NATIVE_UI_CAMPAIGN_RESULTS_2026-09-24.md) |
| [UI_LAYER](docs/UI_LAYER.md) | [UI validation](docs/UI_LAYER_VALIDATION.md) | [HUMAN_MUSIC_ARCHITECTURE](docs/HUMAN_MUSIC_ARCHITECTURE.md) |

The [validation index](docs/VALIDATION_INDEX.md) preserves the historical evidence
trail; the [expressivity campaign](docs/research/AGENT_NATIVE_UI_CAMPAIGN_RESULTS_2026-09-24.md)
tests six consumers against the unchanged public API (it does not claim universal UI
expressivity or stable APIs).

### Repository layout

```
src/          engine: cell/surface/layout/node/diff/ansi/transaction/renderer/
              session/input/scheduler/context/ffi + canvas/glyph/capability/
              scene/story/replication + ui + raster & FX (geom/particles/field/…)
              + audio (DSP, offline renderer, HumanMusic)
include/      gibson.h (canonical C ABI) · gibson.hpp · termframe.h (compat aliases)
bindings/     c/ · cpp/ · python/ · go/    (native-SDK consumers)
examples/     runnable demos, semantic UI galleries and engineering probes
tests/        integration suites (PTY, vt100, goldens, safety, FFI, UI, …)
scripts/      release/ tooling (staging, ABI check, clean-room, preflight)
docs/         design, release, validation, and research docs
```

## Build & test

```bash
cargo build --release                                   # library + .so/.a
cargo test                                              # one known-red upstream acceptance is ignored
cargo clippy --all-targets --all-features -- -D warnings
cargo fmt --check
```

The C and C++ recipes are shown above; the [`bindings/`](bindings) directory holds the
Python and Go wrapper READMEs, and [`docs/RELEASING.md`](docs/RELEASING.md) documents
building against a staged SDK from outside the checkout.

## Contributing

Issues and PRs are welcome. Before a substantive change, skim
[`docs/RELEASE_CONTRACT.md`](docs/RELEASE_CONTRACT.md) (API-stability tiers, the C ABI
policy, and the MSRV floor) so a patch doesn't accidentally break the contract. Please
run the [build & test](#build--test) checks locally. Security reports go through
[`SECURITY.md`](SECURITY.md).

## Support

If LibGibson is useful to you, you can [**buy me a coffee ☕**](https://ko-fi.com/leah2112).

## License

Licensed under either of [Apache License 2.0](LICENSE-APACHE) or
[MIT license](LICENSE-MIT) at your option; both texts are included. See the
[direct-dependency license summary](LICENSES-THIRD-PARTY.md) and the
[security reporting policy](SECURITY.md).

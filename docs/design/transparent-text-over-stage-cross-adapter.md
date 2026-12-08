# Transparent text over a stage, consistent across adapters

Design assessment — **no implementation**. Companion to the #146 kitty keyed
show-through seam (route C, baked full-box passthrough, `fbd26b7`). Written for an
outside read; every load-bearing claim cites `file:line` so it can be checked.

## 0. The ask (recovered)

On the rc.16 presence view the text labels (nameplate `MINERVA · canonical ·
sovereign`, the status line, the `Talk naturally…` placeholder, the `MOCK (no
model)` badge) paint on **opaque per-cell backgrounds** — solid rectangles that
read as "Norton blocks" over the shimmer stage. The surface request is to flatten
them so the text rides the stage. The real request is a **capability**:

> text composited over a *separately-described background layer*, the same
> aesthetic across every render adapter (pure-ascii, bash/ANSI, mate-term, kitty,
> gibson-world-2.0).

Those labels live in the **downstream Minerva consumer app**, not in libgibson.
What libgibson owns, and what this note scopes, is the *mechanism*: the authoring
API, the compositor, and each adapter's honest realization of "no opaque cell
background — composite over whatever is beneath."

## 1. Is `keep_bg` usable for arbitrary text, or is it avatar-only?

**The primitive is fully general. The authoring path is not — it is special-cased
to the kitty pixel-image box.**

`keep_bg` is a **cell-level flag** (`src/cell.rs:777`), independent of images:

> *"with `keep_bg` the blit writes this cell's glyph and foreground but inherits
> the destination's background"* — `src/cell.rs:764-777`.

The compositor honours it for **any** cell in `blit_transparent_clipped`
(`src/surface.rs:258-263`): a `keep_bg` cell takes the destination cell's `bg`,
and the flag is *consumed* only once it meets a real background, so it rides down
through the transparent scratch layers a `Stack` creates
(`src/surface.rs:242-257`). Nothing in that path inspects whether the cell came
from an image or from text — it is a glyph+fg-over-whatever-is-beneath primitive.

The gap is upstream of the compositor:

- The only authoring entry is `Element::show_through()`
  (`src/ui/element.rs:385-388`), which sets `image_show_through`
  (`src/ui/element.rs:169`) and is a documented **no-op on any element kind
  except a pixel-image box** (`src/ui/element.rs:381-384`).
- It compiles only onto a `PixelSource`'s `show_through` field
  (`src/ui/compile.rs:720`), consumed on the kitty pixel route in the adapter
  (`src/graphics/adapter.rs:284-293`) via the baked full-box passthrough.
- **No text or box path ever sets `keep_bg`.** The only `keep_bg = true` writes
  outside tests are the image route; a grep of `src/painter.rs`,
  `src/ui/compile.rs`, `src/node.rs` finds the flag set only in a painter test
  (`src/painter.rs:640`).

So a label *cannot today* declare "no opaque cell bg, composite over the layer
beneath." The plumbing beneath it would already carry that intent faithfully.

### Why the labels are opaque today

The UI is **skin-driven**, and a background is **box-only**:

- `Node::background(Color)` applies only to `col`/`row`/`panel` boxes and is a
  *silent no-op on text*; the doc tells authors to **wrap text in a bg box** to
  give it a background (`src/node.rs:723-738`).
- compile fills panels/cards/sections with `.background(skin.surface)` and runs
  text with `style.bg(skin.well)` (`src/ui/compile.rs:466,493,651,955,960,988`).
  Those opaque fills **are** the Norton blocks.
- `Skin.surface` and `Skin.well` are `Color`, **not** `Option<Color>`
  (`src/ui/skin.rs:147-166`): "this panel has no background" is **not currently
  expressible** in the design grammar.

## 2. Cross-adapter honesty: how is a transparent cell bg handled today?

First, a load-bearing fact about the stage. The shimmer underlay is an
**`RgbRaster` at `(width, 2·height)`** — one sample per cell across, two down —
realized as **half-block cells** (`src/stage/raster_plane.rs:86-101,183-184`;
`src/stage/driver.rs:75,366-372`). It is **cell backgrounds, not a pixel-graphics
image.** Only the avatar body is a true kitty graphics placement. Therefore
*text over the stage is text cells over half-block cells on every adapter* — the
kitty graphics protocol is not even in that path.

On the wire a text cell **is** the pixel; there is no "underneath" at emit time.
`bg: None` emits SGR `49` = **terminal-default background**, not "keep what is
below" (`src/ansi.rs:197-221`). So "composite over the stage" has to be resolved
in the **Surface compositor** (where `keep_bg` lives), *before* the renderer. By
the time a `keep_bg` text cell reaches the ANSI backend its `bg` is already the
shimmer color at that cell. Given that:

| adapter | color model | transparent-bg text today | verdict |
|---|---|---|---|
| **pure-ascii** | `ColorDepth::Mono` — no color emitted (`src/capability.rs:36,325`) | no bg layer exists at all; shimmer is absent; text is glyphs only | **graceful**: `keep_bg` is a harmless no-op, text always legible |
| **bash / mate-term (Ansi16/256)** | 16/256 palette, quantized (`src/capability.rs:327-329`) | `keep_bg` resolves to the underlay cell bg; emitted as nearest palette bg | **graceful**: shimmer shows, banded to palette |
| **truecolor ANSI** | 24-bit (`src/ansi.rs:217-218`) | `keep_bg` resolves to exact underlay bg; text rides the shimmer | **works, cell-granular** |
| **kitty** | truecolor cells + graphics *for the avatar only* | identical to truecolor ANSI — text is still cells, not graphics | **works, cell-granular** |
| **gibson-world-2.0** | (planned true-alpha renderer) | n/a yet — the natural home for real per-pixel alpha | **upgrade target** |

**Nothing breaks. The single fidelity limit is cell granularity**, and it is the
same limit on every colored adapter, so the aesthetic stays consistent:

1. **One bg color per cell.** A text run can ride the shimmer, but each glyph cell
   carries exactly one background sample.
2. **Half-vertical-resolution under text.** A half-block stage cell encodes *two*
   vertical samples (fg = top, bg = bottom, glyph `▀`). A text glyph overwriting
   `▀` keeps only the **bottom** sample as its bg, so the shimmer's vertical
   resolution halves *under glyphs* (unchanged everywhere else). Minor, graceful,
   identical across colored adapters.

This is why the existing `keep_bg` approach is already the cross-adapter-honest
one: text is cells everywhere, so one mechanism degrades predictably from
truecolor → palette → mono, and gibson-world-2.0 later lifts the ceiling to true
alpha **without changing the authoring surface**.

## 3. Gap + proposed design

Two layers describe the frame already: the **stage** (`RgbRaster` underlay +
planes, `src/stage/driver.rs`) and the **UI tree** composited over it. The missing
piece is a way for a *text/box element* to declare it belongs on the stage's
background rather than carrying its own fill — and for that intent to survive down
to the one general primitive that already exists (`keep_bg`).

### Model: a transparent-background style, not a new layer system

Do **not** introduce a parallel layer engine. The layering is already the
stage-underlay + UI-tree split. Add one expressible intent:

**(a) `Element::over_stage()` (name TBD) — the text twin of `show_through()`.**
A silent no-op on kinds it cannot mean anything for, exactly like `placeholder()`
and `show_through()` (`src/ui/element.rs:363-388`). It marks a text run / box as
*"emit no opaque cell background; composite my glyph + fg over whatever is
beneath."*

**(b) `Skin.surface` / `Skin.well` become `Option<Color>` — OR** add a
`Chrome::Ghost` / a skin flag so a panel can resolve to *no fill*
(`src/ui/skin.rs:147-166`, `src/ui/compile.rs:987-988`). `None` surface ⇒ the
box's cells are `keep_bg` instead of an opaque `.background()` fill. This is the
change that lets the **consumer** flatten the presence-view chrome by choosing a
"stage" skin, without touching layout.

**(c) Compile sets `keep_bg` on the produced cells** when (a) or (b) is in force,
instead of `style.bg(skin.well)` / `.background(skin.surface)`
(`src/ui/compile.rs:955,960,466`). No new compositor code — it already honours the
flag (`src/surface.rs:258`).

### How each adapter renders it (all from the one `keep_bg` cell)

- **ascii / mono** → flag is inert; glyphs only (already graceful).
- **ANSI / mate-term / truecolor** → compositor resolves `keep_bg` to the underlay
  cell bg; renderer emits it (exact or quantized). No new renderer code.
- **kitty** → identical; text stays cells. (If a *box* that is `keep_bg` ever
  overlaps the avatar's graphics placement, the box must stay a non-fill so the
  image is not occluded — a constraint to note, not code, since the presence
  labels do not overlap the avatar.)
- **gibson-world-2.0** → the same `over_stage`/`None`-surface intent is the hook
  for **true per-pixel alpha**: translucent label backings and anti-aliased glyph
  edges over a continuous background, no cell-granularity limit. The authoring
  surface does not change; only this adapter's realization gets richer.

### What this deliberately is **not**

- Not a z-ordered multi-layer document model. The stage/UI split suffices.
- Not a per-glyph alpha channel in `Cell`. The honest cross-adapter unit stays the
  cell; alpha is a gibson-world-2.0 realization detail, not a wire/`Cell` concept.
- Not a `stage_bake`. Baking (`src/graphics/adapter.rs:340`,
  `bake_passthrough`) is only for the kitty *pixel body*; text needs none —
  `keep_bg` on the cells is the whole mechanism.

## 4. Sizing

**(a) Minimal: flatten the presence-view labels with primitives that exist
today.** The compositor primitive exists and is adapter-consistent; what is
missing is the authoring path (§1). Two sub-cases:

- *If the consumer can carry a custom skin/panel:* make `surface`/`well`
  optional (or add a ghost chrome) + teach compile to emit `keep_bg` for a
  `None` fill. Small: one skin-field change, one compile branch, a regression
  test per adapter tier. **~½–1 day of furnace-gated work**, no new concepts.
- *Pure "today, zero libgibson change":* a consumer *can* approximate it now only
  by authoring text with `style.bg` set to the stage color it already knows —
  brittle, not truly "composite over," and it breaks the moment the shimmer
  animates. **Not adapter-honest; not recommended.** The honest minimal fix needs
  the small change above.

**(b) Full cross-adapter layered capability.** Add `Element::over_stage()`, make
the skin surfaces optional, thread `keep_bg` through compile for both text runs
and box fills, document the cell-granularity contract, and gate regression tests
across mono/ansi16/ansi256/truecolor/kitty. This is **mechanism-complete on every
*current* adapter** because text is already cells everywhere —
**~2–4 days** furnace-gated, dominated by the compile threading and the
cross-tier test matrix, *not* by new rendering. The **true-alpha** realization is
a **gibson-world-2.0 work item**, deferred with the rest of that adapter; the API
designed here is forward-compatible with it by construction.

### Bottom line

The hard part — a general, compositor-level "glyph+fg over whatever is beneath"
primitive that is honest from truecolor down to mono — **already shipped with the
#146 seam** (`keep_bg`, `src/cell.rs:777`, `src/surface.rs:258`). The remaining
work is almost entirely **authoring ergonomics**: let a text run or a panel *say*
"no opaque background," and let a skin *express* "no surface." One intent, one
flag, five adapters, no new layer engine.

## 5. Implementation (rc.16, DEATH-TO-NORTON L1) — landed

What was actually built, with two corrections that moved where the fix lives.

### Two corrections to §1–§3

1. **Not only "background is box-only": `Skin::resolve` injects the surface colour
   into every semantic text style.** `src/ui/skin.rs:242-256` unconditionally sets
   `.bg(surface)` on `text`/`muted`/`accent`/…/`link`, so even a bg-free run paints an
   opaque block. A painter-only change cannot undo an inherited style fill — the authored
   "no-paint / inherit" intent must survive the style overlay **and both** the raw and
   semantic compile paths. It does, because the intent rides on the node and is resolved at
   paint time, after styles are applied.
2. **`bg: None` is overloaded.** A transparent scratch cell and an opaque
   terminal-default cell both carry `bg: None`, so the old resolver (`dst_bg.is_none()`)
   could not tell "ride down" from "stop at an occluder"; a resolved inherit could ride past
   a terminal-default floor into a deeper layer, or escape to the renderer still flagged.
   The `transparent` flag is the real discriminator.

### What landed

- **Compositor (`src/surface.rs`).** One rule, `resolve_keep_bg_over_dst`, used by both the
  blit path (`blit_transparent_clipped`) and direct text painting: ride a `transparent`
  destination with the flag intact; at an **opaque** destination inherit its background, or
  resolve to `Color::Reset` (terminal default) when that opaque cell has `bg: None`. The
  opaque root surface (`Surface::new`) is thus the resolution floor — no unresolved
  `keep_bg` flag can escape to output.
- **Authoring intent (`src/node.rs`).** `BackgroundIntent { Paint, Inherit }` (default
  `Paint` ⇒ byte-identical output) on every `Node`; `Node::over_backdrop()` /
  `Node::background_intent(..)`. `Inherit` text ⇒ `keep_bg` ink; `Inherit` box ⇒ NO PAINT
  (no fill cell at all — not a rectangle of inherited blanks, which would erase the glyphs
  below; see §2 property 3 vs 4).
- **Semantic path (`src/ui/element.rs`, `src/ui/compile.rs`).** `Element::over_backdrop()`;
  compile stamps the intent onto the produced node after the lowering match, so it overrides
  the opaque skin-surface background the resolved styles injected (correction 1).
- **Generic, not stage-specific.** `background_intent` / `over_backdrop` name no stage, so a
  future GUI realizes the same intent (true per-pixel alpha in gibson-world-2.0) with no
  authoring change.

### Public API (for the consumer)

- `gibson::BackgroundIntent` (`Paint` | `Inherit`, `Default = Paint`).
- `Node::over_backdrop()`, `Node::background_intent(BackgroundIntent)`, field
  `Node::background_intent`.
- `Element::over_backdrop()`, `Element::background_inherit()` (getter).
- **C ABI v1 unchanged** (67/67 baseline symbols present); no wire/serde change, no
  `#[repr(C)]` struct touched, no public `Skin`/`Style` literal changed. `Skin.surface` /
  `well` stay colour tokens.

### Scoped remainder (NOT in this slice)

- An optional **surface role/policy on `Skin`** (flat/inherit) so a panel/well resolves to
  no fill without the consumer marking each node — compare `Chrome::Editorial`; keep the
  colour tokens, add a policy, do not make them `Option`.
- Threading `over_backdrop` through rich-text spans and the many chrome
  `.background(skin.surface)` / `style.bg(skin.well)` fills in `compile.rs`.
- The exhaustive cross-adapter matrix (wide-unicode/combining/emoji, cursor, selection,
  placeholders incl. blank input, modal/reverse) × (direct | Stack | viewport/clipped) ×
  per-tier goldens + an ANSI-reconstruction oracle; and the gibson-world-2.0 true-alpha
  realization.

### Witness

`tests/compositor_backdrop_intent.rs` (7 tests, green): inherit rides a transparent layer to
the deep background; **stops** at an opaque terminal-default boundary (does not ride into a
deeper layer); an inherited blank overwrites the glyph beneath (why a no-fill box must be
no-paint); a no-paint box preserves what is beneath; no residual `keep_bg` flag escapes;
authored text rides the underlay; a semantic label inherits the backdrop, not the skin
surface. Reverting the resolver to pre-seam logic turns the boundary and no-residual tests
red — a true red→green.

# Kitty Graphics Wiring Slice — SCOPE FOR GO

**Status:** PROPOSAL, uncommitted. Awaiting GOD/owner authorization to **unfreeze a bounded slice**.
**Author:** LibGibson session (GUNNY consolidation pass), 2026-12-04.
**Owner decision requested:** GO / NO-GO / GO-WITH-CONDITIONS.
**Scope basis:** `docs/design/v0.9-kitty-graphics-route.md` §8, §9, §10, §11, §12. This slice realizes
the integration that design doc **already specified** in §12 ("GREEN adds, outside this slice") and
never wired. No new design; no new abstraction.

---

## 0. Objective (one line)

Wire the **already-built** kitty graphics route into the live render pipeline so that, on a
kitty-capable true-color terminal, an opted-in pixel image box is painted as **actual pixels**
instead of cell-glyph art — with the existing cell encoder as the **guaranteed, byte-identical
fallback** everywhere else.

### Why now (the trigger)
Audit finding (2026-12-04): **100% of raster/sprite/avatar output reaches the terminal via the cell
encoder** — `src/stage/raster_plane.rs:369` calls `pixels.to_surface()` unconditionally; there is no
capability branch anywhere in the render path. The kitty protocol encoder and per-frame plan are
fully implemented but **unwired** (`src/graphics/mod.rs`: *"nothing here is wired into the renderer,
Context or the session"*). That unwired seam is the whole reason output tops out at truecolor
text-mode cell-art. Owner (Leah) has asked to scope closing it.

---

## 1. Current state — what is DONE vs what is UNWIRED (with receipts)

| Capability | State | Evidence |
|---|---|---|
| Detect kitty/sixel terminals | ✅ **built** | `src/capability/probe.rs` — parses `ESC _ G … ESC \`, `kitty_graphics`/`sixel` verdicts |
| `pixel_route(cap, depth, force, get_env)` capability policy | ✅ **built** | design §10/§12; returns `Pixels` or `Fallback(reason)` |
| RGBA → kitty protocol encoder | ✅ **built, spec-accurate** | `src/graphics/kitty.rs:74` `kitty_transmit_rgba` (chunked base64, `m=1/m=0`), `kitty_place_virtual`, `kitty_delete`, `placeholder_cells` |
| `ImageCache` (residency cap, eviction, salt) | ✅ **built** | `src/graphics/kitty.rs` (`ImageCache::ensure`, `teardown_bytes`) |
| `KittyFramePlan` per-frame adapter engine | ✅ **built, GREEN** | `src/graphics/frame.rs` — `begin_frame → place → end_frame → commit`; pinned by `tests/kitty_frame_plan.rs` |
| Consumer shape (pixel + cell-fallback transaction) | ✅ **exercised** | `codex/persona-kitty-consumer` → `examples/kitty_frame_transaction.rs` |
| **Element → adapter → renderer → session WIRING** | 🔴 **UNWIRED — this slice** | `src/graphics/frame.rs:6` *"nothing here writes to a terminal, and nothing is wired into the renderer, Context or the session"* |

**The engine is finished. This slice is the last mile of plumbing, nothing more.**

---

## 2. The slice = design §12 "GREEN adds, outside this slice" + §8 teardown

Verbatim from the design doc's own enumeration, turned into work items:

- **W1 — Source-preserving pixel image element.** An image element (a `Node::raster`/`ui::image`
  variant) that takes and keeps an `Arc<RgbaRaster>` — the *same shape* as `stage::RasterPlane.source`.
  It carries **no route**: no `PixelRoute` field, no `ImageCache` handle on the element or
  `ImageOptions`. The semantic tree stays backend-neutral (design §12, release-owner ruling
  2026-11-20 from the Gibson World GW1 compatibility check — a future native backend consumes the
  same element + source).
- **W2 — Kitty-vs-cell decision as a terminal-adapter step on the lowered frame.** Per image box the
  adapter calls `pixel_route` + `ImageCache::ensure` and feeds `KittyFramePlan::place`, then paints
  **either** the placeholder cells (`BoxPlacement::Pixels`) **or** the cell-encoder surface
  (`BoxPlacement::Fallback`). Decision recomputed **every frame** from
  `(capability, depth, environment, residency)` (design §9 rule 2).
- **W3 — Renderer transaction hook.** A renderer hook drains `KittyFramePlan`'s pending graphics
  bytes **ahead of the frame's cell bytes, inside the same wire transaction** (`src/transaction.rs`,
  `src/renderer.rs`). `commit` fires only after the write succeeds (design §9 rule 1 — pixels are
  never claimed before a successful write).
- **W4 — Teardown + panic wiring (design §8).** `delete_all_images()` on explicit restore, `Drop`,
  and the process-global panic hook. **Best-effort only** — the library installs no termination-signal
  handler (`src/lib.rs:28`), so a SIGKILL/OOM can leak resident images; this limit is documented, not
  solved here.

---

## 3. Architecture invariants (NON-NEGOTIABLE — the GO is conditioned on these)

1. **Capability-gated.** Pixels only when `pixel_route` returns `Pixels`. Unknown/Unsupported cap,
   depth below TrueColor, and (by default) tmux/screen/SSH all fall back (design §10). Traditional
   terminal compatibility — explicitly an architectural keeper — is never degraded.
2. **Cell encoder is the guaranteed fallback and is byte-identical to today.** Default `HalfBlock`
   fallback must be byte-for-byte identical to current `ui::image` output (design §9). This is a
   **regression lock**, not a hope (see V2).
3. **Backend-neutral semantic tree.** The kitty decision lives *only* in the terminal adapter step,
   so Gibson World's future native backend reuses the same element + source raster. No renderer or
   `Context` coupling beyond the W3 drain hook (design §12).
4. **Same-transaction emission.** Graphics bytes and cell bytes ship in one transaction; a
   partial-write leaves no half-placed image claimed as on-screen (ties to RELEASE_CONTRACT §9
   renderer recovery).
5. **History is never pixel** (design §11). Commit-to-history always compiles the encoder form;
   scrollback/copy-paste stays readable.
6. **No new dependency.** Encoder is hand-rolled base64, zero deps. Stays that way.
7. **C ABI untouched.** Rust-only first, exactly as `ui`/`audio` landed. `GIBSON_ABI_VERSION` stays
   **1**, 67 symbols. No C ABI expansion in this slice.

---

## 4. Feature gate & production-pin safety

- New Cargo feature **`kitty-graphics`, default OFF** — same precedent as `figure`.
- **The default build and the rc.14 production pin (sprite-only, `5b2ee68d`) are unaffected** — no
  code path changes unless the feature is enabled AND the application opts in AND the terminal is
  capable. Minerva's current consumer contract does not move until she opts in.
- This also resolves the standing audit nit: the unwired `graphics` module stops being dead weight on
  the default public surface and becomes an opt-in, exercised capability.

---

## 5. Risk register (the hard parts — named, not hidden)

| # | Risk | Mitigation / why bounded |
|---|---|---|
| R1 | Cell diff mangles placeholder cells (U+10EEEE + diacritics, fg = image id) | Placeholders **are** `Cell`s in a `Surface` — the existing diff/clip/compositor already move/hide/restore them (design §0). V1 asserts the diff preserves them exactly. |
| R2 | Partial terminal write leaves an image half-transmitted | Same-transaction emission + `commit`-after-write-success (design §9 r1); claim stops at "bytes emitted" (§9 r4). |
| R3 | Resize/scroll re-sends uploads or corrupts placement | Re-anchor repaints cells with same ids → **no re-upload** (design §11); placement re-created only on a real box-size change. |
| R4 | Multiplexer/SSH silently drop or corrupt APC | Off by default for tmux/screen/STY/SSH (design §10); `force` is the app's explicit opt-in only. |
| R5 | Panic/SIGKILL leaks resident images | Teardown + panic hook (W4) is best-effort; signal-kill leak documented (`lib.rs:28`), bounded by residency cap. |
| R6 | Depth drops below TrueColor mid-session → id corruption | Per-frame recompute turns pixel boxes into encoder boxes next frame (design §9 r2). |

No risk here is open-ended — each has an owner ruling or an existing mechanism behind it.

---

## 6. Verification plan (step-7 discipline — compilation is NOT proof)

- **V1 — Headless byte-stream assertions (CI-able, no kitty terminal needed).** Capture the emitted
  transaction bytes on the wired path; assert transmit/place/delete APC sequences, chunk boundaries,
  and **ordering** (graphics before cell bytes). Extends `tests/kitty_frame_plan.rs` across the W3 seam.
- **V2 — Fallback parity regression lock (CI-able).** For Unknown/Unsupported cap, depth < TrueColor,
  and tmux/SSH env, assert the output is **byte-identical** to the current cell-encoder path. This is
  the invariant-2 guard.
- **V3 — Real-terminal visual capture (manual / at-checkpoint, OUT of CI).** Run in kitty/ghostty/
  wezterm; headless screenshot of pixel vs fallback; deliver to Leah as **PNG stills + an MP4** for
  any motion (her viewer renders GIFs static — MP4 for animation). Explicitly named as manual visual
  verification per the checkpoint rule; CI has no kitty terminal.
- **Consumer shape:** reuse Codex's `examples/kitty_frame_transaction.rs`; do not build a second one.

---

## 7. Scope boundaries — explicit NON-goals

- ❌ Sixel, iTerm2, ReGIS — separate slices.
- ❌ 3D embodiment / `raster3d` wiring — unrelated deferred lineage.
- ❌ C ABI expansion — Rust-only first.
- ❌ Multiplexer passthrough APC framing — design unverified item 8; `force` only.
- ❌ Any change to the default build or the rc.14 production pin.
- ❌ Animation/motion model changes — the frame-demand/omission-stop semantics are reused as-is.

---

## 8. Release classification

Additive, experimental, Rust-only, default-off feature. Per `docs/RELEASE_CONTRACT.md` this is the
"new experimental Rust surface" shape (as `ui`→0.2.0, `audio`→0.4.0) → candidate **0.10.0 milestone**,
or a patch given it is default-off — **release-owner call**. `GIBSON_ABI_VERSION` stays 1; MSRV 1.85;
Linux x86_64. ROADMAP completion-audit gate applies at release.

---

## 9. Coordination & GO conditions

- **Codex is live on `codex/persona-kitty-consumer`** (hands-off codex/*). If GO: coordinate the
  consumer example with Codex so the seam is built once, not twice.
- **GOD/owner GO required** before any code lands; the build+verify runs through the single-furnace
  `bin/heavy` lease.
- Minerva's production contract is untouched until she opts into `kitty-graphics`.

---

## 10. Decomposition (each step independently verifiable)

1. **W1** pixel image element (`Arc<RgbaRaster>`, route-free) — unit tests on lowering.
2. **W2** adapter decision step (`pixel_route` + `ImageCache::ensure` + `KittyFramePlan::place`).
3. **W3** renderer transaction drain hook (graphics bytes before cell bytes, commit-after-write).
4. **W4** teardown + panic `delete_all_images()`.
5. **V1** headless byte-stream tests (extend `tests/kitty_frame_plan.rs`).
6. **V2** fallback byte-parity regression lock.
7. **V3** manual real-terminal capture → PNG/MP4 for owner sign-off.

**Size (honest):** medium. The engine (encoder, `ImageCache`, `pixel_route`, `KittyFramePlan`) is
already built and GREEN; this slice is integration + verification, not new rendering machinery.

---

## 11. GUNNY's recommendation

**GO-WITH-CONDITIONS.** The hard engineering is done and test-pinned; the risk is wiring risk, which
V1+V2 lock down without a kitty terminal in CI. Conditions = the §3 invariants, the default-off gate,
and V2 byte-parity as a hard merge gate. This is a bounded, reversible, capability-gated slice — the
antithesis of the unsupervised feature-sprawl the freeze exists to stop.

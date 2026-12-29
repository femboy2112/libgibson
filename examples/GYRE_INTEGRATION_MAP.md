# Amethyst Gyre — recipe → call-site map (Minerva integration lookahead)

Companion to `examples/gyre_qual.rs` (visual + fallbacks) and `examples/gyre_contract.rs`
(frame-demand). **G2 verdict: REUSE — no new primitive.** The Gyre is a composition recipe
over primitives already on `main`; this maps each recipe element to its exact `gibson` call
site so Wave-2 GHOST wiring is copy-from-reference, not rediscovery. No library edit is needed
for any of it, including the three owner-verdict params (amethyst-led / diamond / mono ring+mark).

Crate lib name = `gibson` (package `libgibson`). All paths below are `src/…` in this repo.

## Recipe vocabulary → call sites

| Recipe element | Call site | Signature | Role in the Gyre |
|---|---|---|---|
| Leading-point emission | `raster_fx::radial_glow` — `src/raster_fx.rs:253` | `radial_glow(x: f32, y: f32, radius: f32) -> f32` | Soft 0..1 falloff for the bright orbiting head; sample per pixel at `(x-lx, y-ly)`. |
| Color ramp | `raster_fx::palette` — `src/raster_fx.rs:304` | `palette(value: f32, low: Rgb, high: Rgb) -> Rgb` | **VERDICT 1 (amethyst-led):** `low = amethyst` (body), `high = gold` (hot core/accent). `Rgb = (u8,u8,u8)` (`raster.rs:8`). |
| Fading trail | `raster_fx::FeedbackBuffer` — `src/raster_fx.rs:168` | `new(w: u16, h: u16, half_life: Duration)` `:178` · `update(dt: Duration, &RgbRaster) -> &RgbRaster` `:210` · `raster() -> &RgbRaster` `:241` · `reset()` `:190` · `resize(w,h)` `:198` | Explicit-dt decay `history·2^(−dt/half_life) + input`. Feed each frame's emission; `half_life` sets trail length (qual used 170 ms). |
| Bloom (optional) | `raster_fx::RasterFx::Glow` via `apply_chain` — `src/raster_fx.rs:14` / `:41` | `apply_chain(&mut RgbRaster, &[RasterFx])` · `Glow { radius, threshold, strength }` | Keep **modest** so highlights don't wash to white and swallow the amethyst (that was D2). Reusable `RasterFxWorkspace::apply` `:55` avoids per-frame alloc. |
| Resting ring (mono/reduced) | `raster_fx::ring` — `src/raster_fx.rs:294` | `ring(x: f32, y: f32, radius: f32, width: f32) -> f32` | **VERDICT 3:** the ring+mark form. See `reduced_motion_source()` in `gyre_qual.rs` — the reference composition for mono + reduced-motion. |
| Source plane buffer | `raster::RgbaRaster` — `src/raster/rgba.rs:24` | `new(w,h)` · `set(x,y,[r,g,b,a])` `:152` · `pixels_mut()` `:145` · `from_rgb(&RgbRaster)` `:124` | Straight-alpha `Rgba = [u8;4]` (`:12`). Build the Gyre source here; alpha = per-pixel luminance in the qual. |
| Center mark | *(Minerva's stamp into the `RgbaRaster` source)* | `RgbaRaster::set(x, y, [r,g,b,255])` | **VERDICT 2 (diamond):** stamp a **filled rhombus** ≥~3 px — a radius-1 plus reads as `+` at terminal px. Recipe is mark-agnostic; composite is indifferent to mark content. |
| Composite onto underlay | `raster::composite_over` — `src/raster/rgba.rs:172` | `composite_over(dst: &mut RgbRaster, src: &RgbaRaster, x: i32, y: i32)` | Center the source over the host's dark underlay (signed px offset). `flatten` `:209` / `downscale_area` `:229` also available. |
| Mono realization | `RgbRaster::to_mono_surface` — `src/raster.rs:230` | `-> Surface` (Braille dot-density) | Feed it the **ring+mark** composite, NOT the bloom (D4). `to_surface` `:186` = half-block color path. |
| Color downsampling | `capability::quantize_color` — `src/capability.rs:295` | `quantize_color(Color, ColorDepth) -> Option<Color>` | `ColorDepth` (`:34`) ladder `TrueColor→Ansi256→Ansi16→Mono`. Central quantizer owns the wire color; don't hand-roll. |

## Stage wiring (from `gyre_contract.rs` — the frame-demand reference)

| Concern | Call site | Notes |
|---|---|---|
| Mount point | `stage::RasterPlane` — `src/stage/raster_plane.rs:21` | `{ anchor: RasterAnchor::Key(Key::named("minerva.gyre")), source: Arc<RgbaRaster>, offset_px: (i32,i32), z: i32 }`. `RasterAnchor::Key` `:12` keeps identity with `UiRuntime`; avoid `FramePath` `:15` (unstable). |
| Limits | `stage::RasterLimits` — `:34` | `{ planes, nodes, pixels }` budget; `resolve_frame` returns `RasterError` `:46` if exceeded. |
| Driver | `stage::PresentationDriver::new` — `src/stage/driver.rs:231` | `new(PresentationOptions { transition, cadence }) -> Result` (`:49`; transition ≤ 400 ms, cadence ≠ 0). |
| Resolve a frame | `PresentationDriver::resolve_frame` — `:261` | Takes `now: Duration`, `FrameParts<A>` (`:72`: `compiled, viewport, underlay, planes, focus, demands, omissions, motion`), `RasterLimits`. |
| Frame demand | `ui::experience::FrameDemand` — `src/ui/experience/grammar.rs:31` | `OnChange` `:35` · `After(Duration)` `:40` · `fps(u32)` `:46`. Per-source via `SourceDemand { key, demand }` (`driver.rs:63`). |
| Timed-demand probe | `PresentationDriver::next_deadline` — `:244` | `-> Option<Duration>`. `None` = no timed demand (idle). |
| Motion gate | `ui::motion::MotionPreference` — `src/ui/motion.rs:13` | `None / Reduced / Full`; driver snaps segments when `!= Full`. |

## G3 semantics contract (verified in `gyre_contract.rs`)

1. **Active:** include `SourceDemand { key, demand: FrameDemand::After(cadence) }` (12–20 FPS) → `next_deadline()` is `Some`.
2. **Stop** (complete / cancel / link-loss / failure / hidden): **omit the source from the roster** → `next_deadline()` is `None`, **no idle loop**. (Omission retires the source; this is the whole stop mechanism — do not special-case.)
3. **Reduced motion:** `MotionPreference::None` → one static mark; present the ring+mark source.
4. Never animate the caret (separate semantic paint, untouched by the plane). Never cover/impersonate an authority prompt. Independent STOP unaffected.

## Owner-verdict params (all presentation-side, zero lib edit)

- **Amethyst-led** → `palette(low = amethyst, high = gold)` + modest `Glow`. (fixes D2)
- **Diamond mark** → filled rhombus ≥~3 px stamped into the `RgbaRaster` source. (fixes D1)
- **Mono = ring+mark** → branch source form on `ColorDepth::Mono` (and `MotionPreference != Full`): feed the `reduced_motion_source()`-style ring+mark composite, not the quantized bloom. (adopts D4)

## Measured (release, from the examples)

- Recipe source build (emission + trail + bloom + alpha + mark): **15.0 µs/frame**
- Composite over 160×44 underlay (largest): **14.8 µs/frame**
- `resolve_frame` @80×24, full pipeline incl. UI compile: **157 µs/frame** (vs 62 ms budget @16 FPS)
- Idle frames demanded while inactive: **0**

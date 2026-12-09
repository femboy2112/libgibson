# RC17 — pending RED fixtures (NOT in the cargo test graph)

GOD / Operation INTEGRATED MINERVA, W0. These `.rs` files live in a **subdirectory** of `tests/`,
so cargo never builds them as test targets. They reference **types/fields/methods that do not exist
at the candidate base `d249f17`** (`seam/background-ink-compositing-l1-20261207`). Per the W0 rule
("RED means compiles-and-fails against real types — NOT fails-to-compile; if a fixture references
unlanded types, keep it cargo-safe out of the test graph and say so"), they are parked here as the
precise W1 implementation target. Promote each (move up to `tests/`, delete the `compile_error!`
guard) when the named API lands, and it becomes a runnable RED→GREEN witness.

| File | Cause (VISUAL.md) | Missing API it names | Owner |
|---|---|---|---|
| `scene_depth_per_destination.rs` | #3 "resolve the scene once and sample per destination" (scene-depth sampling) | a per-destination sampler that transforms resolved logical bounds into an adapter's own sample space (physical backdrop continuous across drawable pixels; half-block encoder samples the same scene at its own resolution); `PlacedImage` readback fields `realized_fit` / `downgrade_reason` / `source_digest` / `fitted_content_rect`; `Cover`/`PortraitCrop` must stop silently lowering to contain | **libgibson** |
| `bake_cost_on_hit.rs` | #4 "qualify compositing and cost" (budget metrics) | opt-in `InstrumentTelemetry`-style counters on the adapter (`bake_calls`, `bytes_hashed`, `uploads`) so a terminal-side cache **hit** can be proven NOT to pay a whole CPU bake before lookup (libgibson #143) | **libgibson** |
| `bound_master_selection_minerva.rs` | "bound master selection (after a Being switch)" | Minerva `src/avatar/canon.rs` `master_body()` process-wide `OnceLock` + `src/glove/flow.rs` `keyed_native()` painting one master regardless of the selected shot/view/expression | **Minerva** (ProjectGHOST) — libgibson provides only the exoneration control in `tests/rc17_visual_cost_ceiling.rs::changed_master_at_same_key_re_selects_content_addressed` |

The LANDED RED/GREEN witnesses that DO compile against `d249f17` are the top-level
`tests/rc17_visual_fidelity.rs` and `tests/rc17_visual_cost_ceiling.rs`, sharing the two scene
controls in `tests/common/rc17_scene_controls.rs`.

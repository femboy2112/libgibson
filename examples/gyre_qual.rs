//! ELOQUENCE Pkg G — Amethyst Gyre render-qualification (G4), VISUAL + FALLBACKS.
//!
//! Proves the Gyre is a COMPOSITION RECIPE over primitives that already ship on
//! main (NO new primitive): raster + raster_fx (FeedbackBuffer / radial_glow /
//! ring / palette / Glow) + composite_over. This binary builds the orbit source
//! with that recipe, composites it over terminal-sized underlays, and dumps PPM
//! frames plus low-color / monochrome / reduced-motion variants, and measures
//! the per-frame recipe cost. No UiRuntime / stage driver here (that is the
//! companion `gyre_contract` binary) so the visual evidence builds on its own.
//!
//! Usage: cargo run --release --example gyre_qual -- <out_dir>

use std::path::{Path, PathBuf};
use std::time::Instant;

use gibson::capability::{quantize_color, ColorDepth};
use gibson::cell::Color;
use gibson::raster::{composite_over, Rgb, RgbRaster, RgbaRaster};
use gibson::raster_fx::{palette, radial_glow, ring, FeedbackBuffer, RasterFx};

// Compact fixed footprint: 10 cells wide x 5 rows => 10x10 raster pixels
// (one cell = 1x2 px). Same absolute footprint at every viewport size.
const CW: u16 = 10;
const CH: u16 = 5;
const WPX: u16 = CW;
const HPX: u16 = 2 * CH;
const FPS: u64 = 16;

// Minerva owns the exact endpoints; representative amethyst -> gold here.
const AMETHYST: Rgb = (150, 96, 206);
const GOLD: Rgb = (255, 198, 72);
const BG: Rgb = (12, 10, 18);
const BLACK: Rgb = (0, 0, 0);

const SIZES: [(u16, u16); 4] = [(40, 15), (80, 24), (104, 32), (160, 44)];

fn orbit_center() -> (f32, f32) {
    (WPX as f32 / 2.0 - 0.5, HPX as f32 / 2.0 - 0.5)
}
fn orbit_radius() -> f32 {
    WPX.min(HPX) as f32 * 0.32
}

/// One frame's emission: a single bright leading point at `phase` in [0,1),
/// colored along the amethyst->gold ramp. Fed into the FeedbackBuffer to leave
/// a fading trail.
fn orbit_emission(phase: f32) -> RgbRaster {
    let mut e = RgbRaster::new(WPX, HPX);
    e.clear(BLACK);
    let (cx, cy) = orbit_center();
    let r = orbit_radius();
    let theta = phase * std::f32::consts::TAU;
    let (lx, ly) = (cx + r * theta.cos(), cy + r * theta.sin());
    let col = palette(phase, AMETHYST, GOLD);
    for y in 0..HPX as i32 {
        for x in 0..WPX as i32 {
            let v = radial_glow(x as f32 - lx, y as f32 - ly, 1.5); // 0..1
            if v > 0.003 {
                e.set(
                    x,
                    y,
                    (
                        (col.0 as f32 * v) as u8,
                        (col.1 as f32 * v) as u8,
                        (col.2 as f32 * v) as u8,
                    ),
                );
            }
        }
    }
    e
}

/// Build the straight-alpha source plane from an accumulated trail raster:
/// optional bloom, alpha = per-pixel luminance, plus the opaque central mark.
fn source_from_rgb(trail: &RgbRaster, bloom: bool) -> RgbaRaster {
    let mut rgb = trail.clone();
    if bloom {
        RasterFx::apply_chain(
            &mut rgb,
            &[RasterFx::Glow {
                radius: 2,
                threshold: 40,
                strength: 1.2,
            }],
        );
    }
    let mut src = RgbaRaster::new(WPX, HPX);
    for y in 0..HPX as i32 {
        for x in 0..WPX as i32 {
            let (r, g, b) = rgb.get(x, y).unwrap();
            let lum = r.max(g).max(b);
            src.set(x, y, [r, g, b, lum]);
        }
    }
    // Central Minerva mark: small opaque gold diamond (always recognizable).
    let (cx, cy) = ((WPX / 2) as i32, (HPX / 2) as i32);
    for (dx, dy) in [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)] {
        src.set(cx + dx, cy + dy, [GOLD.0, GOLD.1, GOLD.2, 255]);
    }
    src
}

/// Accumulate `frames` of orbit motion into a FeedbackBuffer and return the
/// final trail raster (leading point bright, tail fading).
fn accumulate(frames: usize, loop_frames: usize) -> RgbRaster {
    let dt = std::time::Duration::from_nanos(1_000_000_000 / FPS);
    let mut fb = FeedbackBuffer::new(WPX, HPX, std::time::Duration::from_millis(170));
    for k in 0..frames {
        let phase = (k % loop_frames) as f32 / loop_frames as f32;
        fb.update(dt, &orbit_emission(phase));
    }
    fb.raster().clone()
}

/// Composite a source plane over a terminal-sized dark underlay, centered.
fn compose_over_viewport(cols: u16, rows: u16, src: &RgbaRaster) -> RgbRaster {
    let mut under = RgbRaster::new(cols, 2 * rows);
    under.clear(BG);
    let ox = (cols as i32 - WPX as i32) / 2;
    let oy = (2 * rows as i32 - HPX as i32) / 2;
    composite_over(&mut under, src, ox, oy);
    under
}

/// Reduced-motion / none: one stationary recognizable mark (faint full ring +
/// opaque central gold mark), no trail, no animation.
fn reduced_motion_source() -> RgbaRaster {
    let mut rgb = RgbRaster::new(WPX, HPX);
    rgb.clear(BLACK);
    let (cx, cy) = orbit_center();
    let r = orbit_radius();
    for y in 0..HPX as i32 {
        for x in 0..WPX as i32 {
            let v = ring(x as f32 - cx, y as f32 - cy, r, 0.9); // 0..1 gaussian ring
            if v > 0.02 {
                let g = v * 0.65;
                rgb.set(
                    x,
                    y,
                    (
                        (AMETHYST.0 as f32 * g) as u8,
                        (AMETHYST.1 as f32 * g) as u8,
                        (AMETHYST.2 as f32 * g) as u8,
                    ),
                );
            }
        }
    }
    source_from_rgb(&rgb, false)
}

/// Per-pixel color-depth quantization preview (what capability::quantize_color
/// does on the wire). Mono returns no color, so it is handled separately.
fn quantize_preview(rgb: &RgbRaster, depth: ColorDepth) -> RgbRaster {
    let mut out = rgb.clone();
    for y in 0..rgb.height() as i32 {
        for x in 0..rgb.width() as i32 {
            let (r, g, b) = rgb.get(x, y).unwrap();
            let q = quantize_color(Color::Rgb(r, g, b), depth)
                .map(|c| c.to_rgb())
                .unwrap_or((0, 0, 0));
            out.set(x, y, q);
        }
    }
    out
}

/// Monochrome silhouette preview: the luminance that RgbRaster::to_mono_surface
/// dithers into Braille dot density. Thresholded here for a crisp still.
fn mono_preview(rgb: &RgbRaster) -> RgbRaster {
    let mut out = RgbRaster::new(rgb.width(), rgb.height());
    for y in 0..rgb.height() as i32 {
        for x in 0..rgb.width() as i32 {
            let (r, g, b) = rgb.get(x, y).unwrap();
            let lum = (r as u32 * 2 + g as u32 * 5 + b as u32) / 8;
            let v = if lum > 22 { 255u8 } else { 0 };
            out.set(x, y, (v, v, v));
        }
    }
    out
}

fn dump(path: &Path, raster: &RgbRaster) {
    let f = std::fs::File::create(path).expect("create ppm");
    raster.write_ppm(f).expect("write ppm");
    println!(
        "  wrote {} ({}x{} px)",
        path.display(),
        raster.width(),
        raster.height()
    );
}

fn main() {
    let out = std::env::args()
        .nth(1)
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("gyre_qual_out"));
    std::fs::create_dir_all(&out).expect("mkdir out");
    println!("Amethyst Gyre G4 visual qual -> {}", out.display());

    // Steady-state trail (12 frames over a 16-frame loop), one still per size.
    let loop_frames = FPS as usize;
    let trail = accumulate(12, loop_frames);
    let src = source_from_rgb(&trail, true);
    for (cols, rows) in SIZES {
        let frame = compose_over_viewport(cols, rows, &src);
        dump(&out.join(format!("size_{cols}x{rows}.ppm")), &frame);
    }

    // Motion strip at 80x24: 8 frames across one loop (continuing accumulation).
    {
        let dt = std::time::Duration::from_nanos(1_000_000_000 / FPS);
        let mut fb = FeedbackBuffer::new(WPX, HPX, std::time::Duration::from_millis(170));
        let steps = 8usize;
        for i in 0..steps {
            // advance two sub-steps per captured frame for a visible gap
            for s in 0..2 {
                let k = i * 2 + s;
                let phase = (k % loop_frames) as f32 / loop_frames as f32;
                fb.update(dt, &orbit_emission(phase));
            }
            let s = source_from_rgb(fb.raster(), true);
            let frame = compose_over_viewport(80, 24, &s);
            dump(&out.join(format!("motion_{i}.ppm")), &frame);
        }
    }

    // Reduced-motion still at 80x24.
    dump(
        &out.join("reduced_80x24.ppm"),
        &compose_over_viewport(80, 24, &reduced_motion_source()),
    );

    // Low-color + monochrome previews from the 80x24 steady-state composite.
    let base = compose_over_viewport(80, 24, &src);
    dump(
        &out.join("ansi256_80x24.ppm"),
        &quantize_preview(&base, ColorDepth::Ansi256),
    );
    dump(
        &out.join("ansi16_80x24.ppm"),
        &quantize_preview(&base, ColorDepth::Ansi16),
    );
    dump(&out.join("mono_80x24.ppm"), &mono_preview(&base));

    // Exercise the shipped monochrome realization path on the Gyre output.
    let mono_surface = base.to_mono_surface();
    println!(
        "to_mono_surface(): {}x{} cells over {} total (shipped Braille mono path runs on Gyre output)",
        mono_surface.width,
        mono_surface.height,
        mono_surface.cells.len()
    );

    // ---- Measured recipe cost (the per-frame work Minerva adds) ----
    let dt = std::time::Duration::from_nanos(1_000_000_000 / FPS);
    let mut fb = FeedbackBuffer::new(WPX, HPX, std::time::Duration::from_millis(170));
    let n = 2000;
    let t0 = Instant::now();
    for k in 0..n {
        let phase = (k % loop_frames) as f32 / loop_frames as f32;
        fb.update(dt, &orbit_emission(phase));
        let s = source_from_rgb(fb.raster(), true);
        std::hint::black_box(&s);
    }
    let per_build = t0.elapsed() / n as u32;

    let t1 = Instant::now();
    for _ in 0..n {
        let f = compose_over_viewport(160, 44, &src);
        std::hint::black_box(&f);
    }
    let per_composite_160 = t1.elapsed() / n as u32;

    println!("--- MEASURED (release) ---");
    println!("footprint: {CW}x{CH} cells = {WPX}x{HPX} px");
    println!("recipe source build (emission+trail+bloom+alpha+mark): {per_build:?}/frame");
    println!("composite over 160x44 underlay (largest): {per_composite_160:?}/frame");
    println!("DONE");
}

//! ELOQUENCE Pkg G — Amethyst Gyre render-qualification (G4), FRAME-DEMAND CONTRACT.
//!
//! Drives the REAL stage::PresentationDriver to prove the G3 semantics with no
//! new primitive: frames are demanded only while active (FrameDemand::After),
//! demand STOPS when the source is omitted from the roster (next_deadline None,
//! no idle loop), and reduced motion yields a single static frame. Also measures
//! resolve_frame cost. Companion to the `gyre_qual` visual binary.
//!
//! Usage: cargo run --release --example gyre_contract

use std::sync::Arc;
use std::time::{Duration, Instant};

use gibson::raster::{RgbRaster, RgbaRaster};
use gibson::stage::*;
use gibson::ui::experience::FrameDemand;
use gibson::ui::prelude::*;

const CW: u16 = 10;
const CH: u16 = 5;
const COLS: u16 = 80;
const ROWS: u16 = 24;
const FPS: u64 = 16;

fn tree() -> Element<()> {
    column::<()>()
        .key("root")
        .width(COLS)
        .height(ROWS)
        .child(
            column::<()>()
                .key("minerva.gyre")
                .width(CW)
                .height(CH),
        )
}

fn static_source() -> RgbaRaster {
    let mut s = RgbaRaster::new(CW, 2 * CH);
    for p in s.pixels_mut() {
        *p = [150, 96, 206, 180];
    }
    s
}

/// Resolve one frame at `now` with the given demand roster and motion; return
/// (driver.next_deadline(), due_sources this frame).
fn step(
    driver: &mut PresentationDriver,
    ui: &mut UiRuntime<()>,
    now: Duration,
    src: &Arc<RgbaRaster>,
    key: &Key,
    demands: &[SourceDemand],
    motion: MotionPreference,
) -> (Option<Duration>, usize) {
    let compiled = ui
        .frame(
            &tree(),
            UiEnvironment {
                width: COLS,
                height: ROWS,
                motion,
                ..Default::default()
            },
            now,
        )
        .expect("compile frame");
    let underlay = RgbRaster::new(COLS, 2 * ROWS);
    let plane = RasterPlane {
        anchor: RasterAnchor::Key(key.clone()),
        source: Arc::clone(src),
        offset_px: (0, 0),
        z: 0,
    };
    let frame = driver
        .resolve_frame(
            now,
            FrameParts {
                compiled,
                viewport: (COLS, ROWS),
                underlay: &underlay,
                planes: &[plane],
                focus: None,
                demands,
                omissions: &[],
                motion,
            },
            RasterLimits {
                planes: 4,
                nodes: 128,
                pixels: 65536,
            },
        )
        .expect("resolve frame");
    (driver.next_deadline(), frame.snapshot.due_sources.len())
}

fn main() {
    let mut ui: UiRuntime<()> = UiRuntime::new(skins::SWISS_SIGNAL);
    let mut driver = PresentationDriver::new(PresentationOptions {
        transition: Duration::from_millis(0),
        cadence: Duration::from_nanos(1_000_000_000 / FPS),
    })
    .expect("driver");
    let src = Arc::new(static_source());
    let key = Key::named("minerva.gyre");
    let cadence = Duration::from_nanos(1_000_000_000 / FPS);
    let active = [SourceDemand {
        key: key.clone(),
        demand: FrameDemand::After(cadence),
    }];
    let inactive: [SourceDemand; 0] = [];

    println!("Amethyst Gyre G4 — frame-demand contract");
    println!("state           now(ms)  demand   next_deadline  due   note");

    let mut now = Duration::ZERO;
    let mut idle_frames_demanded = 0usize;
    for i in 0..3 {
        let (nd, due) = step(&mut driver, &mut ui, now, &src, &key, &active, MotionPreference::Full);
        println!(
            "active-reply    {:>7}  After    {:<13}  {}    stream frame {i}",
            now.as_millis(),
            nd.is_some(),
            due
        );
        now += cadence;
    }
    // Partial stream frame — still active.
    let (nd, due) = step(&mut driver, &mut ui, now, &src, &key, &active, MotionPreference::Full);
    println!(
        "partial-stream  {:>7}  After    {:<13}  {}    still active",
        now.as_millis(),
        nd.is_some(),
        due
    );
    now += cadence;
    // Completion / cancel / link-loss / failure / hidden: OMIT the source.
    let (nd, due) = step(&mut driver, &mut ui, now, &src, &key, &inactive, MotionPreference::Full);
    println!(
        "cancel/complete {:>7}  (omit)   {:<13}  {}    demand STOPS (no idle loop)",
        now.as_millis(),
        nd.is_some(),
        due
    );
    if nd.is_some() {
        idle_frames_demanded += 1;
    }
    now += cadence;
    // A further inactive tick: still no demand (idle frame count stays 0).
    let (nd, _) = step(&mut driver, &mut ui, now, &src, &key, &inactive, MotionPreference::Full);
    println!(
        "inactive-hold   {:>7}  (omit)   {:<13}  -    stays idle",
        now.as_millis(),
        nd.is_some()
    );
    if nd.is_some() {
        idle_frames_demanded += 1;
    }
    now += cadence;
    // Reduced motion: host stops After-demands, presents ONE static frame.
    let (nd, _) = step(&mut driver, &mut ui, now, &src, &key, &inactive, MotionPreference::None);
    println!(
        "reduced-motion  {:>7}  (omit)   {:<13}  -    one static mark",
        now.as_millis(),
        nd.is_some()
    );
    now += cadence;

    println!("\nIDLE FRAMES DEMANDED while inactive: {idle_frames_demanded} (expect 0)");

    // ---- resolve_frame cost (active, 80x24) ----
    let n = 1000u32;
    let mut t_now = now + cadence;
    let t0 = Instant::now();
    for _ in 0..n {
        let _ = step(&mut driver, &mut ui, t_now, &src, &key, &active, MotionPreference::Full);
        t_now += cadence;
    }
    let per = t0.elapsed() / n;
    println!("resolve_frame @80x24 (active, full pipeline incl. UI compile): {per:?}/frame");
    println!("DONE");
}

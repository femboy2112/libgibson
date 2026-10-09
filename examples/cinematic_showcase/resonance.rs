//! **F1 - Resonance -> Orbit.** A vertical slice of the "one item survives a change
//! of representation" thesis: a REAL `gibson::plot` Spectrum observable becomes the
//! Orbital experience grammar, and ONE identity - the key `"peak-45hz"` - is carried
//! across the change and *asserted* to survive (see the tests at the bottom).
//!
//! Ooh yeah, can do! Here is the whole slice in one breath:
//!
//! ```text
//!  spectrum() + 3 Annotation::Point{label = key}        (observatory.rs, app-owned data)
//!        | plot::compile  (we KEEP the PlotLayout - plot::plot would discard it)
//!        v
//!  PlotLayout.annotations[Point{label:"peak-45hz", x_px, y_px}]  + PlotTransform2D
//!        | anchors()  - the plot-side identity, read back from the layout
//!        v
//!  Experience { Collection[ Item(key = label, Media(seed)) ] }   - label == key
//!        | ExperienceRuntime -> Orbital, selection parked on the key (constant!)
//!        v
//!  Presented { receipt }  --  required_semantics / Presented::check / check_rendered
//! ```
//!
//! ## Honest boundaries (read these)
//!
//! * **label == key is a showcase-local convention**, NOT a library guarantee. The
//!   plot layer only carries an opaque `label: String`; the experience layer only
//!   carries an opaque `Key`. *This file* decides they are the same string. Nothing in
//!   `gibson` enforces it, and a different annotation label would silently break the
//!   bridge (the test below would catch it, the library would not).
//! * What survives is the **key** and the **seed-derived look** (the orb Orbital draws
//!   is a pure function of the item's `Media` seed). This is NOT a data-level
//!   plot -> ring transform: no spectrum value drives any orbit geometry, and the
//!   orb is not "the peak made round". The seed is a hash of the key, nothing more.
//! * Determinism: grammar springs are history-dependent behind a `RefCell`. This slice
//!   rebuilds a FRESH [`ExperienceRuntime`] per frame, parked on the key, so a frame is
//!   a pure function of `(edit, w, h)` - a backwards seek cannot change it. The price
//!   is that the Orbital ring never *travels* here (its spring starts at rest on the
//!   selection); the orb simply is where the selection says.
//! * "Looks right" is the maintainer's eye. Tests prove identity and determinism only.

#![allow(dead_code)]

use crate::observatory::{self, SPECTRUM_PEAKS};
use crate::shot::GrammarId;
use crate::showcase::{grammar_surface, Msg, OBSERVATORY_BG, PANEL_T0, VAPOR95_BG};
use crate::texture::{surface_to_raster, CELL_PX};
use gibson::capability::ColorDepth;
use gibson::plot::{
    self, Annotation, PlotError, PlotLayout, PlotReport, PlotSpec, PlotView, ProjAnnotation,
};
use gibson::raster::RgbRaster;
use gibson::timeline::Timeline;
use gibson::ui::element::Key;
use gibson::ui::experience::{
    apply_intent, required_semantics, Action, Content, Destination, Experience, ExperienceRuntime,
    Intent, Item, Media, Presented, Priority, RequiredSemantics,
};
use gibson::ui::skin::UiEnvironment;
use gibson::{Rect, SubcellGlyphMode, Surface};
use std::cell::RefCell;
use std::time::Duration;

/// THE identity under test. The plot annotation's `label` and the experience item's
/// `Key` are both exactly this string (the showcase-local label == key convention).
pub const PEAK_KEY: &str = "peak-45hz";

/// Human titles for the three resonances, index-aligned with [`SPECTRUM_PEAKS`].
const PEAK_TITLES: [&str; 3] = ["6 Hz hum", "45 Hz resonance", "310 Hz whine"];

/// Colour of the peak markers on the plot.
const PEAK_COLOR: (u8, u8, u8) = (255, 232, 170);

/// One resonance, as the application knows it (before any plot or grammar sees it).
#[derive(Clone, Debug, PartialEq)]
pub struct Peak {
    /// Stable identity: `peak-<hz>hz`. Used as the plot label AND the item key.
    pub key: String,
    pub title: &'static str,
    pub hz: f64,
    /// Model power at the peak centre (`observatory::spectrum_power(hz)`).
    pub power: f64,
}

/// The app-owned peak table, derived from the same [`SPECTRUM_PEAKS`] the film's
/// Spectrum scene draws.
pub fn peaks() -> Vec<Peak> {
    SPECTRUM_PEAKS
        .iter()
        .zip(PEAK_TITLES)
        .map(|(&(hz, _amp, _wid), title)| Peak {
            key: format!("peak-{}hz", hz.round() as u64),
            title,
            hz,
            power: observatory::spectrum_power(hz),
        })
        .collect()
}

/// The film's Spectrum scene, plus one `Annotation::Point` per resonance whose
/// `label` is the peak's key. The label IS the identity that must survive.
pub fn resonance_plot(t: f64) -> Option<(PlotSpec, PlotView)> {
    let (mut spec, view) = observatory::spectrum(t)?;
    for p in peaks() {
        spec = spec.annotate(Annotation::Point {
            x: p.hz,
            y: p.power,
            label: p.key,
            color: PEAK_COLOR,
        });
    }
    Some((spec, view))
}

/// The plot side of the slice: the compiled layout (KEPT, unlike `plot::plot`), its
/// execution receipt, and the realized surface.
pub struct PlotSide {
    pub layout: PlotLayout,
    pub report: PlotReport,
    pub surface: Surface,
}

/// Compile + render the annotated spectrum at shot-local time `t` into `w x h` cells
/// using `plot::compile` and `plot::render` directly.
pub fn plot_side(t: f64, w: u16, h: u16) -> Result<PlotSide, PlotError> {
    // `spectrum()` is `None` only if its hard-coded view ranges were invalid; the
    // plot layer has no better-fitting error than the X-domain one.
    let (spec, view) = resonance_plot(t).ok_or(PlotError::InvalidXAxisDomain)?;
    let (layout, report) = plot::compile(&spec, &view, Rect::new(0, 0, w, h))?;
    let surface = plot::render(&layout, SubcellGlyphMode::Braille2x4);
    Ok(PlotSide {
        layout,
        report,
        surface,
    })
}

/// A peak's anchor as the *layout* reports it: the identity (`key`, from the point
/// label) plus where the compiled plot put it, and the datum read back through the
/// layout's own transform.
#[derive(Clone, Debug, PartialEq)]
pub struct PeakAnchor {
    pub key: String,
    /// Braille-subpixel position inside the plot rect (`ProjAnnotation::Point`).
    pub x_px: i32,
    pub y_px: i32,
    /// `PlotTransform2D::unproject(x_px, y_px)` - the datum the pixel stands for
    /// (quantized to the subpixel grid).
    pub hz: f64,
    pub power: f64,
}

impl PeakAnchor {
    /// The terminal cell the anchor lands in, in the plot surface's coordinates
    /// (mirrors how `plot::render` places a point's label).
    pub fn cell(&self, layout: &PlotLayout) -> (u16, u16) {
        (
            layout.plot_rect.x + (self.x_px.max(0) as u16) / 2,
            layout.plot_rect.y + (self.y_px.max(0) as u16) / 4,
        )
    }
}

/// Every labelled `Point` the layout kept, as anchors. A peak the projection
/// clipped does not appear here - so everything downstream is derived from what
/// actually survived compilation.
pub fn anchors(layout: &PlotLayout) -> Vec<PeakAnchor> {
    let Some(transform) = layout.transform else {
        return Vec::new();
    };
    layout
        .annotations
        .iter()
        .filter_map(|a| match a {
            ProjAnnotation::Point {
                x_px, y_px, label, ..
            } => {
                let (hz, power) = transform.unproject(*x_px as f64, *y_px as f64);
                Some(PeakAnchor {
                    key: label.clone(),
                    x_px: *x_px,
                    y_px: *y_px,
                    hz,
                    power,
                })
            }
            _ => None,
        })
        .collect()
}

/// FNV-1a of the key: the item's `Media` seed. The orb Orbital draws is a pure
/// function of this seed, so the *look* is a function of the identity.
pub fn seed_of(key: &str) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_5eb3;
    for byte in key.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// The destination key the peaks live under.
pub const DEST_KEY: &str = "resonances";

/// Build the experience FROM the plot anchors (label -> `Item` key), assigning each
/// item's `Media` seed with `seed`. `PEAK_KEY` is `Essential`, so the law can never
/// let a grammar drop it. Each item carries a primary action so the action id is
/// also part of what must survive.
pub fn experience_from_anchors(
    anchors: &[PeakAnchor],
    seed: impl Fn(&str) -> u64,
) -> Experience<Msg> {
    let table = peaks();
    let items: Vec<Item<Msg>> = anchors
        .iter()
        .map(|a| {
            let title = table
                .iter()
                .find(|p| p.key == a.key)
                .map(|p| p.title)
                .unwrap_or("resonance");
            let mut item = Item::new(a.key.as_str(), title)
                .subtitle(format!("~{:.0} Hz on the plot", a.hz))
                .media(Media::new(seed(&a.key)))
                .action(Action::new(
                    format!("inspect-{}", a.key),
                    "Inspect",
                    Msg::Open(a.key.clone()),
                ));
            if a.key == PEAK_KEY {
                item = item.priority(Priority::Essential);
            }
            item
        })
        .collect();
    Experience::new("RESONANCES").destination(Destination::new(
        DEST_KEY,
        "Resonances",
        Content::Collection(items),
    ))
}

/// Park the runtime's selection on `key` using only the public intent vocabulary
/// (`Home`, then `Next` until the resolved key matches). Returns whether it landed.
pub fn park_on(
    experience: &Experience<Msg>,
    runtime: &mut ExperienceRuntime<Msg>,
    key: &str,
) -> bool {
    let want = Key::named(key);
    apply_intent(experience, runtime.state_mut(), Intent::Home);
    for _ in 0..=experience
        .destinations
        .iter()
        .map(|d| d.content.selectable_len())
        .max()
        .unwrap_or(0)
    {
        if runtime.state().selected_key(experience).as_ref() == Some(&want) {
            return true;
        }
        apply_intent(experience, runtime.state_mut(), Intent::Next);
    }
    false
}

/// A FRESH runtime parked on `key` - the determinism move. No spring history can
/// leak between frames because no runtime outlives its frame.
pub fn fresh_runtime(experience: &Experience<Msg>, key: &str) -> RefCell<ExperienceRuntime<Msg>> {
    let mut rt = ExperienceRuntime::with_builtins(experience);
    let _landed = park_on(experience, &mut rt, key);
    RefCell::new(rt)
}

/// The Orbital grammar's `Surface` at `w x h`, presentation time `now`, selection
/// parked on `key`. Reuses the showcase's own `grammar_surface` lowering.
pub fn orbit_surface(
    experience: &Experience<Msg>,
    key: &str,
    w: u16,
    h: u16,
    now: Duration,
) -> Surface {
    let ui = fresh_runtime(experience, key);
    grammar_surface(
        experience,
        &ui,
        GrammarId::Orbital,
        w,
        h,
        now,
        ColorDepth::TrueColor,
    )
}

/// The receipt-law inputs for one Orbital presentation: what the semantics REQUIRE
/// and what the grammar actually PRESENTED. The film does not call these today; the
/// slice (and its tests) do.
pub struct OrbitLaw {
    pub required: RequiredSemantics,
    pub presented: Presented<Msg>,
}

impl OrbitLaw {
    /// `Presented::check` - bookkeeping + the render cross-check. Empty = faithful.
    pub fn violations(&self) -> Vec<gibson::ui::experience::LawViolation> {
        self.presented.check(&self.required)
    }
}

/// Present `experience` through Orbital with the selection parked on `key`, via a
/// fresh runtime, returning the required semantics and the `Presented` value.
pub fn orbit_law(
    experience: &Experience<Msg>,
    key: &str,
    w: u16,
    h: u16,
    now: Duration,
) -> OrbitLaw {
    let mut rt = ExperienceRuntime::with_builtins(experience);
    let _landed = park_on(experience, &mut rt, key);
    rt.set_style(GrammarId::Orbital.style());
    let env = UiEnvironment {
        width: w,
        height: h,
        color_depth: ColorDepth::TrueColor,
        ..UiEnvironment::default()
    };
    let required = required_semantics(experience, rt.state());
    let presented = rt.present(experience, &env, now);
    OrbitLaw {
        required,
        presented,
    }
}

// ---------------------------------------------------------------------------------
// The little film: plot hold -> crossfade -> orbit hold. One edit clock, pure frames.
// ---------------------------------------------------------------------------------

/// Which representation a cue shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Beat {
    Plot,
    Orbit,
}

pub const PLOT_HOLD: f32 = 4.0;
pub const FADE: f32 = 2.0;
pub const ORBIT_HOLD: f32 = 4.0;

/// Plot for `PLOT_HOLD`, then the orbit crossfades in over the plot's last `FADE`
/// seconds (`Timeline::crossfade`: the cues overlap and their weights sum to 1).
pub fn timeline() -> Timeline<Beat> {
    Timeline::new()
        .cut(PLOT_HOLD, Beat::Plot)
        .crossfade(ORBIT_HOLD, FADE, Beat::Orbit)
}

pub fn duration() -> f32 {
    timeline().duration()
}

/// The slice's whole rendered state at one edit time, before blending.
pub struct Frame {
    /// Plot texture, if the plot cue is live at this edit time.
    pub plot: Option<RgbRaster>,
    /// Orbit texture, if the orbit cue is live.
    pub orbit: Option<RgbRaster>,
    /// Plot cue weight and orbit cue weight (0 when not live).
    pub w_plot: f32,
    pub w_orbit: f32,
}

/// Render the two representations live at `edit` into `w x h`-cell textures. Pure in
/// `(edit, w, h)`: the plot is a function of its cue-local time; the orbit comes from
/// a fresh runtime parked on [`PEAK_KEY`].
pub fn layers(edit: f32, w: u16, h: u16) -> Frame {
    let tl = timeline();
    let edit = if edit.is_finite() {
        edit.clamp(0.0, (tl.duration() - 1.0e-3).max(0.0))
    } else {
        0.0
    };
    let live = tl.resolve(edit);
    let get = |beat: Beat| live.iter().find(|a| *a.payload == beat).copied();
    let (plot_cue, orbit_cue) = (get(Beat::Plot), get(Beat::Orbit));

    let side = plot_side(
        // The plot always compiles at the Plot cue's local time (cue 0 starts at 0.0).
        edit as f64,
        w,
        h,
    );
    let plot = match (&plot_cue, &side) {
        (Some(_), Ok(s)) => Some(surface_to_raster(&s.surface, OBSERVATORY_BG)),
        _ => None,
    };
    let orbit = orbit_cue.map(|cue| {
        // The experience is rebuilt from the compiled layout's anchors every frame:
        // identity flows layout -> items, never a parallel hard-coded list.
        let anchors = side
            .as_ref()
            .map(|s| anchors(&s.layout))
            .unwrap_or_default();
        let exp = experience_from_anchors(&anchors, seed_of);
        let now = Duration::from_secs_f32((PANEL_T0 + cue.local).max(0.0));
        surface_to_raster(&orbit_surface(&exp, PEAK_KEY, w, h, now), VAPOR95_BG)
    });
    Frame {
        plot,
        orbit,
        w_plot: plot_cue.map(|a| a.weight).unwrap_or(0.0),
        w_orbit: orbit_cue.map(|a| a.weight).unwrap_or(0.0),
    }
}

/// Linear blend of two equal-size rasters: `a * (1 - t) + b * t`, rounded.
fn lerp_raster(a: &RgbRaster, b: &RgbRaster, t: f32) -> RgbRaster {
    let mut out = a.clone();
    let t = t.clamp(0.0, 1.0);
    for (o, (pa, pb)) in out
        .pixels_mut()
        .iter_mut()
        .zip(a.pixels().iter().zip(b.pixels()))
    {
        let mix = |x: u8, y: u8| (f32::from(x) * (1.0 - t) + f32::from(y) * t).round() as u8;
        *o = (mix(pa.0, pb.0), mix(pa.1, pb.1), mix(pa.2, pb.2));
    }
    out
}

/// One film frame at `edit` as a `(w * CELL_PX) x (h * CELL_PX)` raster: the plot,
/// crossfaded into the orbit, with a reticle ringing the `PEAK_KEY` anchor (taken from
/// the layout) that fades out with the plot.
pub fn frame_raster(edit: f32, w: u16, h: u16) -> RgbRaster {
    let f = layers(edit, w, h);
    let total = f.w_plot + f.w_orbit;
    let alpha = if total > 0.0 { f.w_orbit / total } else { 0.0 };
    let (pw, ph) = (
        (u32::from(w) * u32::from(CELL_PX)).clamp(1, u32::from(u16::MAX)) as u16,
        (u32::from(h) * u32::from(CELL_PX)).clamp(1, u32::from(u16::MAX)) as u16,
    );
    let blank = {
        let mut r = RgbRaster::new(pw, ph);
        r.clear(OBSERVATORY_BG);
        r
    };
    let mut out = match (&f.plot, &f.orbit) {
        (Some(p), Some(o)) => lerp_raster(p, o, alpha),
        (Some(p), None) => p.clone(),
        (None, Some(o)) => o.clone(),
        (None, None) => blank,
    };
    if let (Some(_), Ok(side)) = (&f.plot, plot_side(edit as f64, w, h)) {
        if let Some(a) = anchors(&side.layout)
            .into_iter()
            .find(|a| a.key == PEAK_KEY)
        {
            let (cx, cy) = a.cell(&side.layout);
            let (px, py) = (
                (f32::from(cx) + 0.5) * f32::from(CELL_PX),
                (f32::from(cy) + 0.5) * f32::from(CELL_PX),
            );
            draw_reticle(&mut out, px, py, 1.0 - alpha);
        }
    }
    out
}

/// A thin ring of radius ~2.5 cells centred on `(cx, cy)` pixels, at `strength`.
fn draw_reticle(r: &mut RgbRaster, cx: f32, cy: f32, strength: f32) {
    if strength <= 0.0 {
        return;
    }
    let rad = 2.5 * f32::from(CELL_PX);
    let (x0, x1) = (
        (cx - rad - 2.0).floor() as i32,
        (cx + rad + 2.0).ceil() as i32,
    );
    let (y0, y1) = (
        (cy - rad - 2.0).floor() as i32,
        (cy + rad + 2.0).ceil() as i32,
    );
    for y in y0..=y1 {
        for x in x0..=x1 {
            let d = ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt();
            if (d - rad).abs() <= 1.0 {
                r.blend(x, y, PEAK_COLOR, strength.clamp(0.0, 1.0) * 0.9);
            }
        }
    }
}

/// FNV-1a 64 over bytes - a cheap, dependency-free fingerprint for bit-stability checks.
pub fn fnv64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_5eb3;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// The raster as PPM bytes (what the `resonance` capture mode writes).
pub fn ppm_bytes(r: &RgbRaster) -> Vec<u8> {
    let mut v = Vec::new();
    r.write_ppm(&mut v).expect("write to Vec cannot fail");
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use gibson::ui::experience::LawViolation;

    // A hold-sized grid like the film's master size, but fixed so the tests don't
    // depend on stage geometry.
    const W: u16 = 104;
    const H: u16 = 31;

    fn now() -> Duration {
        Duration::from_secs_f32(PANEL_T0)
    }

    /// Plot side: the compiled layout KEEPS the `peak-45hz` anchor, the layout's own
    /// transform agrees with that pixel in both directions, and the label is visibly
    /// on the realized plot surface.
    #[test]
    fn plot_layout_keeps_the_peak_anchor() {
        let side = plot_side(2.0, W, H).expect("annotated spectrum compiles");
        let found = anchors(&side.layout);
        let keys: Vec<&str> = found.iter().map(|a| a.key.as_str()).collect();
        assert_eq!(
            keys,
            ["peak-6hz", "peak-45hz", "peak-310hz"],
            "all three peaks survive projection, in annotation order"
        );
        assert_eq!(side.report.annotations_clipped, 0, "nothing clipped");

        let a = found
            .iter()
            .find(|a| a.key == PEAK_KEY)
            .expect("45 Hz anchor");
        let t = side
            .layout
            .transform
            .expect("non-empty plot has a transform");
        // project(datum) -> the very pixel the layout annotation carries.
        let p45 = peaks().into_iter().find(|p| p.key == PEAK_KEY).unwrap();
        assert_eq!(p45.hz, 45.0);
        let (px, py) = t.project(p45.hz, p45.power).expect("45 Hz is in the view");
        assert_eq!((px.round() as i32, py.round() as i32), (a.x_px, a.y_px));
        // unproject(pixel) -> back to ~45 Hz (log axis; +-0.5 subpixel is a few %).
        assert!(
            (a.hz / 45.0 - 1.0).abs() < 0.06,
            "round-trip stays within a subpixel of 45 Hz, got {}",
            a.hz
        );
        // The anchor is inside the plot's subpixel extent and its cell inside the rect.
        assert!(a.x_px >= 0 && a.x_px < i32::from(side.layout.px_w));
        assert!(a.y_px >= 0 && a.y_px < i32::from(side.layout.px_h));
        let (cx, cy) = a.cell(&side.layout);
        let r = side.layout.plot_rect;
        assert!(cx >= r.x && cx < r.x + r.width && cy >= r.y && cy < r.y + r.height);
        // The key is printed on the realized plot (the label is the visible identity).
        let text = side.surface.to_visible_lines().join("\n");
        assert!(
            text.contains(PEAK_KEY),
            "label {PEAK_KEY} is drawn on the plot"
        );
    }

    /// THE acceptance: the SAME key flows layout label -> Item key -> Orbital
    /// selection -> receipt, and the real receipt law holds with it selected.
    #[test]
    fn peak_45hz_identity_survives_plot_to_orbital() {
        let side = plot_side(2.0, W, H).unwrap();
        let found = anchors(&side.layout);
        let exp = experience_from_anchors(&found, seed_of);

        // (1) label == key: the experience items ARE the layout's labels, in order.
        let Content::Collection(items) = &exp.destinations[0].content else {
            panic!("collection expected");
        };
        let item_keys: Vec<String> = items.iter().map(|i| i.key.to_string()).collect();
        let label_keys: Vec<String> = found.iter().map(|a| a.key.clone()).collect();
        assert_eq!(item_keys, label_keys);

        // (2) The selection is parked on the key, by identity not index.
        let mut rt = ExperienceRuntime::with_builtins(&exp);
        assert!(park_on(&exp, &mut rt, PEAK_KEY));
        let want = Key::named(PEAK_KEY);
        assert_eq!(rt.state().selected_key(&exp), Some(want.clone()));

        // (3) required_semantics names it as the selection, essential, with its action.
        let law = orbit_law(&exp, PEAK_KEY, W, H, now());
        assert_eq!(law.required.selected, Some(want.clone()));
        assert_eq!(law.required.active_destination, Some(Key::named(DEST_KEY)));
        assert!(law.required.essential_items.contains(&want));
        assert!(law
            .required
            .all_items
            .iter()
            .any(|k| *k == Key::named("peak-6hz")));
        assert!(law
            .required
            .actions
            .contains(&Key::named("inspect-peak-45hz")));

        // (4) Orbital's receipt says the same: selected, represented, rastered (the
        // orb is pixels, not a node, so it must be *attested* rastered).
        assert_eq!(law.presented.receipt.style, "ORBITAL");
        assert_eq!(law.presented.receipt.selected, Some(want.clone()));
        assert!(law.presented.receipt.items.contains(&want));
        assert!(law.presented.receipt.rastered.contains(&want));

        // (5) The full gate: Presented::check (= check_rendered over the element tree).
        assert_eq!(law.violations(), Vec::<LawViolation>::new());
        // ... and PresentationReceipt::check_rendered itself, so the assertion is on the
        // receipt gate, not only the wrapper. `Element`'s key set is crate-private, so
        // we stand in for the keyed nodes with the receipt's destination + action ids
        // (the full-tree check above already proved those are really in the tree).
        let nodes: std::collections::BTreeSet<Key> = law
            .presented
            .receipt
            .destinations
            .iter()
            .chain(law.presented.receipt.actions.iter())
            .cloned()
            .collect();
        assert!(law
            .presented
            .receipt
            .check_rendered(&nodes, &law.required)
            .is_empty());
        // The item key is carried by the rastered attestation ALONE: with no keyed nodes
        // at all, the only unrendered claims are destinations/actions - never an item.
        let none = std::collections::BTreeSet::new();
        let bare = law.presented.receipt.check_rendered(&none, &law.required);
        assert!(!bare.contains(&LawViolation::UnrenderedClaim(want.clone())));
        assert!(law.presented.receipt.rastered.contains(&want));
    }

    /// Controls: the gate has teeth. Strip the key from a receipt, or select a
    /// different peak, and the law (or the identity compare) must object.
    #[test]
    fn law_catches_a_lost_or_retargeted_identity() {
        let side = plot_side(2.0, W, H).unwrap();
        let exp = experience_from_anchors(&anchors(&side.layout), seed_of);
        let want = Key::named(PEAK_KEY);

        // Lost item: remove the key from items and rastered -> SilentLoss/Essential.
        let law = orbit_law(&exp, PEAK_KEY, W, H, now());
        let mut tampered = law.presented.receipt.clone();
        tampered.items.retain(|k| *k != want);
        tampered.rastered.retain(|k| *k != want);
        let v = tampered.check(&law.required);
        assert!(
            v.contains(&LawViolation::SilentLoss(want.clone())),
            "dropping the essential key must be a SilentLoss, got {v:?}"
        );

        // Claim without a render: keep the claim, remove the attestation.
        let mut unrendered = law.presented.receipt.clone();
        unrendered.rastered.retain(|k| *k != want);
        let v = unrendered.check_rendered(&Default::default(), &law.required);
        assert!(v.contains(&LawViolation::UnrenderedClaim(want.clone())));

        // Retargeted selection: parked elsewhere, the receipt's selection is NOT ours.
        let other = orbit_law(&exp, "peak-6hz", W, H, now());
        assert_eq!(
            other.presented.receipt.selected,
            Some(Key::named("peak-6hz"))
        );
        assert_ne!(other.presented.receipt.selected, Some(want));
        assert!(other.violations().is_empty(), "still lawful, just not ours");
    }

    /// Seed-look survival: the orb is a function of the item's seed. Same
    /// experience -> same picture; change ONLY peak-45hz's seed -> the picture moves.
    #[test]
    fn orb_look_follows_the_items_seed() {
        let side = plot_side(2.0, W, H).unwrap();
        let found = anchors(&side.layout);
        let base = experience_from_anchors(&found, seed_of);
        let again = experience_from_anchors(&found, seed_of);
        let reseeded = experience_from_anchors(&found, |k| {
            if k == PEAK_KEY {
                seed_of(k) ^ 0xA5A5_A5A5_5A5A_5A5A
            } else {
                seed_of(k)
            }
        });
        let a = orbit_surface(&base, PEAK_KEY, W, H, now());
        let b = orbit_surface(&again, PEAK_KEY, W, H, now());
        let c = orbit_surface(&reseeded, PEAK_KEY, W, H, now());
        assert_eq!(a, b, "same item data -> byte-identical Orbital surface");
        assert_ne!(
            a, c,
            "a different seed on the selected item changes the orb"
        );
    }

    /// The #1 trap: history. Render t, render a LATER t, then render t again - the
    /// first and last must be byte-identical. And the same t twice back to back.
    #[test]
    fn frames_are_pure_in_edit_time() {
        // Surface-level (the contract asked for): orbit + plot surfaces.
        let side_a = plot_side(2.0, W, H).unwrap();
        let _later = plot_side(3.5, W, H).unwrap();
        let side_b = plot_side(2.0, W, H).unwrap();
        assert_eq!(side_a.surface, side_b.surface, "plot Surface repeats");
        assert_eq!(side_a.layout, side_b.layout, "PlotLayout repeats");

        let exp = experience_from_anchors(&anchors(&side_a.layout), seed_of);
        let o1 = orbit_surface(
            &exp,
            PEAK_KEY,
            W,
            H,
            Duration::from_secs_f32(PANEL_T0 + 1.0),
        );
        let _ = orbit_surface(
            &exp,
            PEAK_KEY,
            W,
            H,
            Duration::from_secs_f32(PANEL_T0 + 3.0),
        );
        let o2 = orbit_surface(
            &exp,
            PEAK_KEY,
            W,
            H,
            Duration::from_secs_f32(PANEL_T0 + 1.0),
        );
        assert_eq!(o1, o2, "Orbital Surface repeats after a later seek");

        // Whole-frame: same edit time twice, with a later and an EARLIER edit between.
        let (w, h) = (48, 16);
        let t = 3.0; // inside the crossfade: both layers live
        let f1 = ppm_bytes(&frame_raster(t, w, h));
        let _ = frame_raster(5.5, w, h);
        let _ = frame_raster(0.25, w, h);
        let f2 = ppm_bytes(&frame_raster(t, w, h));
        assert_eq!(f1, f2, "frame at the same edit time is byte-identical");
        assert_eq!(fnv64(&f1), fnv64(&f2));
        let f_other = ppm_bytes(&frame_raster(3.5, w, h));
        assert_ne!(f1, f_other, "and time still matters");
    }

    /// The crossfade endpoints: pure plot before the overlap, pure orbit after it, and
    /// the cue weights are complementary inside it.
    #[test]
    fn crossfade_endpoints_and_weights() {
        let (w, h) = (48, 16);
        let early = layers(0.5, w, h);
        assert!(early.plot.is_some() && early.orbit.is_none());
        assert_eq!((early.w_plot, early.w_orbit), (1.0, 0.0));

        let mid = layers(3.0, w, h);
        assert!(mid.plot.is_some() && mid.orbit.is_some());
        assert!((mid.w_plot + mid.w_orbit - 1.0).abs() < 1.0e-6);

        let late = layers(5.0, w, h);
        assert!(late.plot.is_none() && late.orbit.is_some());
        assert_eq!((late.w_plot, late.w_orbit), (0.0, 1.0));

        // At the late endpoint the frame IS the orbit texture (no plot residue).
        let exp = experience_from_anchors(&anchors(&plot_side(5.0, w, h).unwrap().layout), seed_of);
        let pure = surface_to_raster(
            &orbit_surface(
                &exp,
                PEAK_KEY,
                w,
                h,
                Duration::from_secs_f32(PANEL_T0 + (5.0 - (PLOT_HOLD - FADE))),
            ),
            VAPOR95_BG,
        );
        assert_eq!(frame_raster(5.0, w, h), pure);
    }

    /// The label == key binding is a convention: prove the test harness would notice
    /// if it broke. A mislabelled annotation yields an experience WITHOUT the key, and
    /// parking on it fails.
    #[test]
    fn broken_label_key_convention_is_detected() {
        let mut found = anchors(&plot_side(2.0, W, H).unwrap().layout);
        for a in &mut found {
            if a.key == PEAK_KEY {
                a.key = "peak-45".to_string(); // someone "tidied" the label
            }
        }
        let exp = experience_from_anchors(&found, seed_of);
        let mut rt = ExperienceRuntime::with_builtins(&exp);
        assert!(!park_on(&exp, &mut rt, PEAK_KEY), "key no longer exists");
    }
}

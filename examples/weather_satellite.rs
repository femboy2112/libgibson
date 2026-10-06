//! EYEWALL — a fictional weather satellite, HALCYON-7, descends into Hurricane Marisol.
//!
//! Built from `docs/CINEMATIC_AUTHORING.md`, `docs/SHOW_PLAN_TEMPLATE.md` and the
//! `examples/recipes/*` only.
//!
//! SHOW PLAN
//! ---------
//! LOGLINE   The storm's arms and the satellite's looping descent are each one
//!           logarithmic spiral. Unrolled into (ln r, bearing) both become straight
//!           lines, and the wind trace's irregular pulses are simply where one line
//!           crosses a set of parallel stripes.
//! ANCHORS   the cloud-top mesh (same vertices in both bases) · the satellite and its
//!           track · the wind trace · the eye.
//! BASES     (1) the storm as a 3-D cloud-top landscape (plan/perspective);
//!           (2) the same mesh bent flat into a (ln r, θ) sheet. The morph is a real
//!           geometric unrolling of every vertex, not a crossfade.
//! ACTS      I establish · II descent · III unroll · IV sheet · V eye · VI reveal
//! REVEAL    the eye is calm; the pressure retrieved from the satellite's own wind
//!           trace (gradient-wind balance) is compared with the model truth, and the
//!           two bases are shown side by side.
//! SCIENCE   Holland (1980) wind/pressure profile, three log-spiral rain bands that
//!           boost the wind, deterministic sensor noise, gradient-wind pressure
//!           retrieval, cloud-top brightness temperature. The scale is fictional.
//!
//! The frame is a pure function of `(edit, nav)`: `edit` is the show clock and `nav`
//! is the viewer's explicit steering state (camera orbit/zoom and the entry bearing).
//!
//!   cargo run --example weather_satellite                  # live
//!   cargo run --example weather_satellite -- at 30 [W H]   # one frame as text
//!   cargo run --example weather_satellite -- ans 30 out.ans [W H]   # one truecolor frame
//!   cargo run --example weather_satellite -- seq DIR [W H FPS]      # truecolor .ans sequence
//!
//! Options for `at`/`seq`: --mono --yaw=R --pitch=R --zoom=R --bearing=R
//! Live keys: arrows orbit/tilt · +/- zoom · a/d steer entry bearing · space pause
//! , . seek 0.5 s · [ ] seek 5 s · 1-6 jump to act · 0 restart · r reset view · q quit

use std::f64::consts::PI;
use std::io;
use std::time::Duration;

use gibson::capability::ColorDepth;
use gibson::context::{Context, RenderMode};
use gibson::geom::Vec3;
use gibson::input::{Event, KeyCode, KeyModifiers};
use gibson::plot::{
    self, Annotation, AxisScale, AxisSpec, FiniteRange, PlotSpec, PlotView, Series,
};
use gibson::raster::{Rgb, RgbRaster};
use gibson::raster3d::{Camera, Fog, Material, Rasterizer, TriangleMesh};
use gibson::timeline::Timeline;
use gibson::ui::skin::UiEnvironment;
use gibson::ui::{raster, screen, skins, App, AppEvent, BuildCx, Control, Element, UiRuntime};
use gibson::{Cell, Color, Glyph, Rect, Style, SubcellGlyphMode, Surface};

// ───────────────────────────── the storm: constants ─────────────────────────────

const RMAX: f64 = 28.0; // radius of maximum wind, km
const HB: f64 = 1.9; // Holland B
const P_ENV: f64 = 1010.0; // hPa
const DP: f64 = 105.0; // hPa pressure deficit
const RHO: f64 = 1.15; // kg/m^3
const FCOR: f64 = 5.0e-5; // Coriolis, 1/s (~20N)
const KT_PER_MS: f64 = 1.943_844;

const KM_PER_UNIT: f64 = 25.0; // horizontal world scale
const VEX: f64 = 0.10; // world units per km of cloud-top height (vertical exaggeration)
const SAT_CLEAR_KM: f64 = 2.8; // satellite skims this far over the cloud tops

const N_ARMS: f64 = 3.0;
const K_ARM: f64 = 1.35; // arm pitch: phase = K_ARM * ln(r/RMAX)
const K_TRACK: f64 = -1.05; // satellite track pitch (differs from arms, so it crosses them)
const SEAM_OFF: f64 = 0.8; // where the sheet's cut sits relative to the track start
const FLIGHT_MIN: f64 = 44.0; // fictional flight minutes from start to end of track

const U_LO: f64 = -2.2; // mesh inner edge, ln(r/RMAX)
const U_HI: f64 = 3.3; // mesh outer edge
const U_START: f64 = 2.466; // track start (r ~ 330 km)
const U_END: f64 = -1.627; // track end (r ~ 5.5 km, inside the eye)

const SHEET_SU: f64 = 1.75; // sheet units per unit of ln r
const SHEET_SZ: f64 = 5.4; // sheet depth for one full turn
const SHEET_UC: f64 = 0.55; // ln r at the sheet's centre

const NR: usize = 96; // mesh rings
const NT: usize = 144; // mesh sectors

const BG: Rgb = (3, 5, 12);

// ───────────────────────────── small math ─────────────────────────────

fn lerp(a: f64, b: f64, t: f64) -> f64 {
    a + (b - a) * t
}

fn smoothstep(e0: f64, e1: f64, x: f64) -> f64 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn lerp_rgb(a: Rgb, b: Rgb, t: f64) -> Rgb {
    let f = |x: u8, y: u8| lerp(x as f64, y as f64, t).round().clamp(0.0, 255.0) as u8;
    (f(a.0, b.0), f(a.1, b.1), f(a.2, b.2))
}

// ───────────────────────────── the storm: physics ─────────────────────────────

/// Holland (1980) gradient wind (m/s) at radius `r_km`.
fn holland_ms(r_km: f64) -> f64 {
    let r = r_km * 1000.0;
    let a = (RMAX * 1000.0).powf(HB);
    let rb = r.powf(HB);
    let e = (-a / rb).exp();
    let t = a * HB * (DP * 100.0) * e / (RHO * rb);
    let fr = FCOR * r / 2.0;
    (t + fr * fr).sqrt() - fr
}

/// Holland pressure profile (hPa): the model truth the retrieval is judged against.
fn pressure_true(r_km: f64) -> f64 {
    let a = (RMAX * 1000.0).powf(HB);
    let rb = (r_km * 1000.0).powf(HB);
    (P_ENV - DP) + DP * (-a / rb).exp()
}

fn radius_km(u: f64) -> f64 {
    RMAX * u.exp()
}

/// Spiral rain-band intensity in `0..1` at (ln r, storm-fixed angle).
fn band(u: f64, th: f64) -> f64 {
    let c = 0.5 + 0.5 * (N_ARMS * (th - K_ARM * u - 0.4)).cos();
    c * c
}

fn band_env(r_km: f64) -> f64 {
    smoothstep(1.3 * RMAX, 2.4 * RMAX, r_km) * (-(r_km / (14.0 * RMAX)).powi(2)).exp()
}

/// Smooth cloud-top height (km), no fine texture. The satellite flies over this.
fn height_smooth(u: f64, th: f64) -> f64 {
    let r = radius_km(u);
    let x = r / RMAX;
    let eye = smoothstep(0.30, 0.95, x);
    let wall = 10.0 * (-((x - 1.12) / 0.5).powi(2)).exp();
    let shield = 3.0 + 3.6 * (-(x / 3.6).powi(2)).exp();
    let h = 1.2 * (1.0 - eye) + eye * (shield + wall + 5.2 * band(u, th) * band_env(r));
    h * (1.0 - smoothstep(2.35, 3.2, u))
}

/// Cloud-top height with fine texture. The mesh is built from this.
fn height_full(u: f64, th: f64) -> f64 {
    let x = radius_km(u) / RMAX;
    let eye = smoothstep(0.30, 0.95, x);
    let tex = 0.35 * (7.0 * th + 3.0 * u).sin() * (5.0 * u - 2.0 * th).cos();
    let edge = 1.0 - smoothstep(2.35, 3.2, u);
    height_smooth(u, th) + tex * eye * edge
}

/// Enhanced-IR style colour ramp on cloud-top height (km): warm sea, cold tops.
fn ramp(h: f64) -> Rgb {
    const STOPS: [(f64, Rgb); 8] = [
        (0.0, (8, 20, 46)),
        (2.0, (24, 56, 96)),
        (4.0, (62, 112, 142)),
        (6.5, (132, 182, 172)),
        (9.0, (238, 216, 122)),
        (11.5, (238, 142, 54)),
        (13.5, (208, 54, 58)),
        (15.5, (255, 196, 238)),
    ];
    if h <= STOPS[0].0 {
        return STOPS[0].1;
    }
    for pair in STOPS.windows(2) {
        let (h0, c0) = pair[0];
        let (h1, c1) = pair[1];
        if h <= h1 {
            return lerp_rgb(c0, c1, (h - h0) / (h1 - h0));
        }
    }
    STOPS[STOPS.len() - 1].1
}

// ───────────────────────────── the track and the instrument ─────────────────────────────

/// `s` in `0..1` is flight progress. ln r falls linearly with it.
fn track_u(s: f64) -> f64 {
    lerp(U_START, U_END, s.clamp(0.0, 1.0))
}

/// Track angle relative to the sheet's mid-line (the unroll coordinate φ in -π..π).
fn track_phi(s: f64) -> f64 {
    SEAM_OFF + K_TRACK * (track_u(s) - U_START) - PI
}

/// Convert the unroll coordinate φ to the storm-fixed angle, given the entry bearing.
fn theta_abs(phi: f64, bearing: f64) -> f64 {
    phi + PI + bearing - SEAM_OFF
}

fn track_theta(s: f64, bearing: f64) -> f64 {
    theta_abs(track_phi(s), bearing)
}

/// The anemometer: Holland wind boosted by rain bands, plus deterministic noise (m/s).
fn wind_measured_ms(s: f64, bearing: f64) -> f64 {
    let u = track_u(s);
    let r = radius_km(u);
    let b = band(u, track_theta(s, bearing)) * band_env(r);
    let noise = 0.7 * ((s * 913.0 + 1.7).sin() + (s * 377.0).sin());
    (holland_ms(r) * (1.0 + 0.3 * b)
        + 18.0 * b
        + 3.2 * (1.0 - smoothstep(0.4 * RMAX, RMAX, r))
        + noise)
        .max(0.0)
}

/// Gradient-wind retrieval of pressure along the track: integrate
/// `dp/dr = rho (V^2/r + f V)` inward from the environment. Returns hPa.
fn pressure_retrieved(s_end: f64, bearing: f64) -> f64 {
    const DS: f64 = 1.0 / 400.0;
    let g = |s: f64| {
        let r = radius_km(track_u(s)) * 1000.0;
        let v = wind_measured_ms(s, bearing);
        (r, RHO * (v * v / r + FCOR * v))
    };
    let mut p = P_ENV;
    let mut s = 0.0;
    let mut prev = g(0.0);
    while s < s_end {
        let next_s = (s + DS).min(s_end);
        let cur = g(next_s);
        p -= 0.5 * (prev.1 + cur.1) * (prev.0 - cur.0) / 100.0;
        prev = cur;
        s = next_s;
    }
    p
}

fn category(kt: f64) -> &'static str {
    match kt {
        k if k < 34.0 => "CALM",
        k if k < 64.0 => "TS",
        k if k < 83.0 => "CAT 1",
        k if k < 96.0 => "CAT 2",
        k if k < 113.0 => "CAT 3",
        k if k < 137.0 => "CAT 4",
        _ => "CAT 5",
    }
}

struct Telem {
    r_km: f64,
    top_km: f64,
    wind_kt: f64,
    band: f64,
    p_est: f64,
    p_true: f64,
    tb_k: f64,
}

fn telemetry(s: f64, bearing: f64) -> Telem {
    let u = track_u(s);
    let th = track_theta(s, bearing);
    let r = radius_km(u);
    let top = height_smooth(u, th);
    Telem {
        r_km: r,
        top_km: top,
        wind_kt: wind_measured_ms(s, bearing) * KT_PER_MS,
        band: band(u, th) * band_env(r),
        p_est: pressure_retrieved(s, bearing),
        p_true: pressure_true(r),
        tb_k: 300.0 - 6.5 * top,
    }
}

// ───────────────────────────── basis change: the unroll ─────────────────────────────

/// Map (ln r, φ) to world (x, z). `m = 0` is the true cartesian annulus; `m = 1` is the
/// flat (ln r, θ) sheet; in between each ring of constant ln r is bent as a circular
/// arc whose length slides from `2πr` to the sheet depth while its sweep angle
/// closes from a full turn to zero. Every vertex keeps its identity throughout.
fn unroll(u: f64, phi: f64, m: f64) -> (f64, f64) {
    let r_w = radius_km(u) / KM_PER_UNIT;
    let len = lerp(2.0 * PI * r_w, SHEET_SZ, m);
    let alpha = 2.0 * PI * (1.0 - m);
    let x_mid = lerp(r_w, SHEET_SU * (u - SHEET_UC), m);
    if alpha < 1e-4 {
        return (x_mid, len * phi / (2.0 * PI));
    }
    let rho = len / alpha;
    let a = phi / PI * alpha * 0.5;
    (x_mid - rho * 2.0 * (a * 0.5).sin().powi(2), rho * a.sin())
}

/// Vertical exaggeration (world units per km). It relaxes as the mesh flattens into a map.
fn vex(m: f64) -> f64 {
    VEX * (1.0 - 0.6 * m)
}

/// World position of a point at (ln r, φ) riding `lift_km` above the smooth cloud tops.
fn world_pos(u: f64, phi: f64, m: f64, bearing: f64, lift_km: f64) -> Vec3 {
    let (x, z) = unroll(u, phi, m);
    let y = (height_smooth(u, theta_abs(phi, bearing)) + lift_km) * vex(m);
    Vec3::new(x as f32, y as f32, z as f32)
}

fn track_pos(s: f64, m: f64, bearing: f64) -> Vec3 {
    world_pos(track_u(s), track_phi(s), m, bearing, SAT_CLEAR_KM)
}

// ───────────────────────────── the edit ─────────────────────────────

/// The act sheet: opaque timeline payload.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Act {
    Establish,
    Descent,
    Unroll,
    Sheet,
    Eye,
    Reveal,
}

impl Act {
    fn title(self) -> &'static str {
        match self {
            Act::Establish => "I  ESTABLISH",
            Act::Descent => "II  DESCENT",
            Act::Unroll => "III  UNROLL",
            Act::Sheet => "IV  THE SHEET",
            Act::Eye => "V  EYE",
            Act::Reveal => "VI  REVEAL",
        }
    }

    fn short(self) -> &'static str {
        match self {
            Act::Establish => "I",
            Act::Descent => "II",
            Act::Unroll => "III",
            Act::Sheet => "IV",
            Act::Eye => "V",
            Act::Reveal => "VI",
        }
    }

    fn caption(self) -> &'static str {
        match self {
            Act::Establish => {
                "Hurricane Marisol, category 5. HALCYON-7 (fictional) begins a terrain-following pass over the cloud tops."
            }
            Act::Descent => {
                "Watch the wind trace: the pulses arrive irregularly, and faster as the satellite spirals in."
            }
            Act::Unroll => {
                "Same mesh, same satellite. Radius becomes ln r, bearing becomes a straight axis. Rings turn into lines."
            }
            Act::Sheet => {
                "In (ln r, bearing) the arms are parallel stripes and the track is one straight line. Wind peaks are stripe crossings."
            }
            Act::Eye => {
                "The sheet curls back into the storm as HALCYON-7 climbs the eyewall and drops into the eye."
            }
            Act::Reveal => "Calm. The eye.",
        }
    }
}

fn film() -> Timeline<Act> {
    Timeline::new()
        .cut(9.0, Act::Establish)
        .cut(18.0, Act::Descent)
        .cut(13.0, Act::Unroll)
        .cut(10.0, Act::Sheet)
        .cut(14.0, Act::Eye)
        .cut(8.0, Act::Reveal)
}

/// Channels of a keyframe: flight progress, morph, yaw, pitch, distance, follow,
/// chase (co-rotate with the satellite), focus height offset.
const CH: usize = 8;
type Key = (f32, [f32; CH]);

fn keys() -> Vec<Key> {
    vec![
        //   t     s     m     yaw    pitch dist  follow chase fy
        (0.0, [0.00, 0.0, -0.55, 0.62, 19.0, 0.0, 0.0, 0.0]),
        (9.0, [0.04, 0.0, 0.35, 0.50, 14.0, 0.4, 0.0, 0.0]),
        (14.0, [0.09, 0.0, 0.0, 0.34, 3.6, 1.0, 1.0, 0.1]),
        (21.0, [0.27, 0.0, 0.0, 0.34, 3.4, 1.0, 1.0, 0.1]),
        (27.0, [0.45, 0.0, 0.0, 1.05, 9.5, 0.6, 0.0, 0.0]),
        (40.0, [0.52, 1.0, 0.0, 1.32, 9.0, 0.0, 0.0, 0.0]),
        (50.0, [0.76, 1.0, 0.0, 1.32, 9.0, 0.0, 0.0, 0.0]),
        (56.0, [0.92, 0.0, 0.0, 1.00, 4.2, 1.0, 1.0, 0.0]),
        (61.0, [1.00, 0.0, 0.5, 1.08, 2.8, 1.0, 1.0, 0.0]),
        (66.0, [1.00, 0.0, 1.1, 0.95, 3.6, 1.0, 1.0, 0.0]),
        (72.0, [1.00, 0.0, 1.9, 0.80, 6.5, 1.0, 1.0, 0.0]),
    ]
}

/// Monotone cubic (PCHIP) interpolation of one channel across the keyframes: no
/// overshoot, so flight progress and the morph never run backwards.
fn pchip(keys: &[Key], ch: usize, t: f32) -> f32 {
    let n = keys.len();
    if t <= keys[0].0 {
        return keys[0].1[ch];
    }
    if t >= keys[n - 1].0 {
        return keys[n - 1].1[ch];
    }
    let i = (0..n - 1).find(|&i| t < keys[i + 1].0).unwrap_or(n - 2);
    let h = |k: usize| keys[k + 1].0 - keys[k].0;
    let d = |k: usize| (keys[k + 1].1[ch] - keys[k].1[ch]) / h(k);
    let tangent = |k: usize| -> f32 {
        if k == 0 || k == n - 1 {
            return 0.0;
        }
        let (d0, d1) = (d(k - 1), d(k));
        if d0 * d1 <= 0.0 {
            return 0.0;
        }
        let (w1, w2) = (2.0 * h(k) + h(k - 1), h(k) + 2.0 * h(k - 1));
        (w1 + w2) / (w1 / d0 + w2 / d1)
    };
    let (m0, m1) = (tangent(i), tangent(i + 1));
    let hh = h(i);
    let x = (t - keys[i].0) / hh;
    let (x2, x3) = (x * x, x * x * x);
    (2.0 * x3 - 3.0 * x2 + 1.0) * keys[i].1[ch]
        + (x3 - 2.0 * x2 + x) * hh * m0
        + (-2.0 * x3 + 3.0 * x2) * keys[i + 1].1[ch]
        + (x3 - x2) * hh * m1
}

// ───────────────────────────── the viewer's steering state ─────────────────────────────

#[derive(Clone, Copy, Debug, Default)]
struct Nav {
    yaw: f32,
    pitch: f32,
    zoom: f32,
    bearing: f32,
}

/// Everything the frame needs from the edit clock and the viewer.
struct Rig {
    s: f64,
    m: f64,
    bearing: f64,
    cam: Camera,
    dist: f32,
    sat: Vec3,
    heading: Vec3,
}

fn rig_at(edit: f32, nav: Nav) -> Rig {
    let ks = keys();
    let ch = |i: usize| pchip(&ks, i, edit);
    let (s, m) = (ch(0) as f64, ch(1) as f64);
    let bearing = nav.bearing as f64;
    let sat = track_pos(s, m, bearing);
    let ahead = track_pos((s + 0.004).min(1.0), m, bearing);
    let behind = track_pos((s - 0.004).max(0.0), m, bearing);
    let mut heading = ahead.minus(behind);
    if heading.length() < 1e-6 {
        heading = Vec3::new(-1.0, 0.0, 0.0);
    }
    let heading = heading.normalize();

    // Chase: sit on the radial line through the satellite (cartesian basis only).
    let phi_cart = track_phi(s);
    let yaw = ch(2) + nav.yaw + (ch(6) * (1.0 - m as f32)) * (PI as f32 * 0.5 - phi_cart as f32);
    let pitch = (ch(3) + nav.pitch).clamp(-1.2, 1.45);
    let dist = (ch(4) * nav.zoom.exp()).clamp(0.6, 80.0);
    let follow = ch(5);
    let storm_focus = Vec3::new(0.0, 0.6, 0.0);
    let focus = Vec3::new(
        storm_focus.x + (sat.x - storm_focus.x) * follow,
        storm_focus.y + (sat.y - storm_focus.y) * follow + ch(7),
        storm_focus.z + (sat.z - storm_focus.z) * follow,
    );
    let eye = Vec3::new(
        focus.x + dist * yaw.sin() * pitch.cos(),
        focus.y + dist * pitch.sin(),
        focus.z + dist * yaw.cos() * pitch.cos(),
    );
    Rig {
        s,
        m,
        bearing,
        cam: Camera {
            position: eye,
            target: focus,
            up: Vec3::new(0.0, 1.0, 0.0),
            fov_y: 0.85,
            near: 0.05,
            far: 160.0,
        },
        dist,
        sat,
        heading,
    }
}

// ───────────────────────────── drawing the world ─────────────────────────────

/// Static ring table: ln r for every mesh ring.
struct World {
    ring_u: Vec<f64>,
}

impl World {
    fn new() -> Self {
        let ring_u = (0..=NR)
            .map(|i| lerp(U_LO, U_HI, i as f64 / NR as f64))
            .collect();
        World { ring_u }
    }
}

fn tri_material(hs: [f64; 3]) -> Material {
    let h = (hs[0] + hs[1] + hs[2]) / 3.0;
    Material {
        color: ramp(h),
        ambient: 0.62,
        diffuse: 0.55,
        emissive: 0.0,
    }
}

/// Depth-tested polyline.
fn polyline(rz: &mut Rasterizer, pts: &[Vec3], cam: &Camera, color: Rgb) {
    for pair in pts.windows(2) {
        rz.line(pair[0], pair[1], cam, color);
    }
}

fn draw_satellite(rz: &mut Rasterizer, rig: &Rig) {
    let sc = 0.2_f32;
    let fwd = rig.heading;
    let up0 = Vec3::new(0.0, 1.0, 0.0);
    let right = up0.cross(fwd);
    let right = if right.length() < 1e-5 {
        Vec3::new(0.0, 0.0, 1.0)
    } else {
        right.normalize()
    };
    let up = fwd.cross(right).normalize();
    // (right, up, fwd) is left-handed when up x fwd = -right; flip winding to keep normals out.
    let flip = right.dot(up.cross(fwd)) < 0.0;
    let mut part = |mesh: &TriangleMesh, at: Vec3, mat: Material| {
        let map = |v: Vec3| {
            rig.sat
                .plus(right.scale((v.x + at.x) * sc))
                .plus(up.scale((v.y + at.y) * sc))
                .plus(fwd.scale((v.z + at.z) * sc))
        };
        for t in &mesh.triangles {
            let (a, b, c) = (
                map(mesh.vertices[t[0]]),
                map(mesh.vertices[t[1]]),
                map(mesh.vertices[t[2]]),
            );
            if flip {
                rz.draw_triangle([a, c, b], &rig.cam, mat);
            } else {
                rz.draw_triangle([a, b, c], &rig.cam, mat);
            }
        }
    };
    let z = Vec3::default();
    part(
        &TriangleMesh::box_xyz(0.7, 0.45, 1.1),
        z,
        Material {
            color: (205, 210, 222),
            ambient: 0.5,
            diffuse: 0.6,
            emissive: 0.0,
        },
    );
    let panel = Material {
        color: (50, 110, 230),
        ambient: 0.5,
        diffuse: 0.5,
        emissive: 0.25,
    };
    part(
        &TriangleMesh::box_xyz(1.7, 0.05, 0.6),
        Vec3::new(1.3, 0.0, -0.1),
        panel,
    );
    part(
        &TriangleMesh::box_xyz(1.7, 0.05, 0.6),
        Vec3::new(-1.3, 0.0, -0.1),
        panel,
    );
    part(
        &TriangleMesh::octahedron(0.28),
        Vec3::new(0.0, 0.34, 0.5),
        Material {
            color: (240, 190, 70),
            ambient: 0.5,
            diffuse: 0.5,
            emissive: 0.3,
        },
    );
}

/// Render the world (cloud mesh, rings, track, satellite) into `rz` for `rig`.
fn draw_world(rz: &mut Rasterizer, world: &World, rig: &Rig) {
    rz.clear(BG);
    rz.cull_backfaces = false;
    rz.fog = Some(Fog {
        color: BG,
        start: rig.dist * 1.1,
        end: rig.dist * 1.1 + 30.0,
    });
    let (m, bearing, cam) = (rig.m, rig.bearing, &rig.cam);

    // Vertices: (ln r, φ) grid. Position follows the unroll; colour follows the height.
    let cols = NT + 1;
    let mut pos = vec![Vec3::default(); (NR + 1) * cols];
    let mut hs = vec![0.0f64; (NR + 1) * cols];
    for (i, &u) in world.ring_u.iter().enumerate() {
        for j in 0..cols {
            let phi = -PI + 2.0 * PI * j as f64 / NT as f64;
            let th = theta_abs(phi, bearing);
            let h = height_full(u, th);
            let (x, z) = unroll(u, phi, m);
            pos[i * cols + j] = Vec3::new(x as f32, (h * vex(m)) as f32, z as f32);
            hs[i * cols + j] = h;
        }
    }
    for i in 0..NR {
        for j in 0..NT {
            let (a, b) = (i * cols + j, (i + 1) * cols + j);
            let (c, d) = (a + 1, b + 1);
            rz.draw_triangle(
                [pos[a], pos[c], pos[b]],
                cam,
                tri_material([hs[a], hs[c], hs[b]]),
            );
            rz.draw_triangle(
                [pos[b], pos[c], pos[d]],
                cam,
                tri_material([hs[b], hs[c], hs[d]]),
            );
        }
    }

    // Range rings and spokes, draped on the clouds; they bend with the mesh.
    let drape = |u: f64, phi: f64| world_pos(u, phi, m, bearing, 0.45);
    for (km, color) in [
        (28.0, (255, 226, 120)),
        (50.0, (92, 124, 160)),
        (100.0, (84, 114, 150)),
        (200.0, (76, 104, 138)),
        (300.0, (68, 94, 126)),
    ] {
        let u = (km / RMAX).ln();
        let pts: Vec<Vec3> = (0..=120)
            .map(|k| drape(u, -PI + 2.0 * PI * k as f64 / 120.0))
            .collect();
        polyline(rz, &pts, cam, color);
    }
    for k in 0..8 {
        let phi = -PI + PI * 0.25 * k as f64;
        let pts: Vec<Vec3> = (0..=60)
            .map(|q| drape(lerp(-1.9, 2.55, q as f64 / 60.0), phi))
            .collect();
        polyline(rz, &pts, cam, (50, 70, 100));
    }

    // The track: travelled part bright, the rest dim.
    let n = 160;
    let pts: Vec<(f64, Vec3)> = (0..=n)
        .map(|k| {
            let s = k as f64 / n as f64;
            (s, track_pos(s, m, bearing))
        })
        .collect();
    for pair in pts.windows(2) {
        let col = if pair[1].0 <= rig.s {
            (90, 255, 225)
        } else {
            (64, 96, 118)
        };
        rz.line(pair[0].1, pair[1].1, cam, col);
        let up = Vec3::new(0.0, 0.012, 0.0);
        rz.line(pair[0].1.plus(up), pair[1].1.plus(up), cam, col);
    }

    // Satellite: body, plus an altitude plumb line and a beacon so it can be found from afar.
    let ground = Vec3::new(
        rig.sat.x,
        rig.sat.y - (SAT_CLEAR_KM * vex(m)) as f32,
        rig.sat.z,
    );
    rz.line(rig.sat, ground, cam, (250, 240, 140));
    let beacon = rig
        .sat
        .plus(Vec3::new(0.0, (0.05 * rig.dist).min(1.2), 0.0));
    rz.line(rig.sat, beacon, cam, (255, 120, 90));
    draw_satellite(rz, rig);
}

// ───────────────────────────── labels in the world ─────────────────────────────

/// A text label pinned to a world point: (cell x, cell y, text, colour).
type Label = (u16, u16, String, Rgb);

/// Pin labels to the satellite and to the range rings. A label is dropped when its
/// anchor is off screen or hidden behind nearer geometry (checked against the z-buffer).
fn world_labels(rz: &Rasterizer, rig: &Rig, w: u16, h: u16) -> Vec<Label> {
    let mut out = Vec::new();
    let (pw, ph) = (w, h * 2);
    let mut taken: Vec<(u16, u16, u16)> = Vec::new(); // (row, x0, x1) spans already used
    let mut pin = |p: Vec3, text: String, color: Rgb, dx: i32| {
        let Some((px, py, depth)) = rig.cam.project(p, pw, ph) else {
            return;
        };
        let (ix, iy) = (px as i32, py as i32);
        let occluded = rz
            .depth(ix, iy)
            .map(|d| d.is_finite() && d < depth * 0.97 - 0.02)
            .unwrap_or(true);
        if occluded {
            return;
        }
        let (cx, cy) = (ix + dx, iy / 2);
        if cx >= 0
            && cy >= 3
            && (cx as usize + text.len()) < w as usize
            && (cy as u16) < h.saturating_sub(3)
        {
            let (row, x0, x1) = (cy as u16, cx as u16, cx as u16 + text.len() as u16 + 1);
            if taken.iter().any(|&(r, a, b)| r == row && x0 < b && a < x1) {
                return;
            }
            taken.push((row, x0, x1));
            out.push((cx as u16, cy as u16, text, color));
        }
    };
    let beacon = rig
        .sat
        .plus(Vec3::new(0.0, (0.05 * rig.dist).min(1.2) + 0.12, 0.0));
    pin(beacon, "HALCYON-7".to_string(), (255, 150, 120), -4);
    let rings: &[(f64, &str)] = if w >= 100 {
        &[
            (28.0, "RMW 28 km"),
            (100.0, "100 km"),
            (200.0, "200 km"),
            (300.0, "300 km"),
        ]
    } else {
        &[]
    };
    for &(km, name) in rings {
        let u = (km / RMAX).ln();
        let p = world_pos(u, -2.55, rig.m, rig.bearing, 0.9);
        pin(p, name.to_string(), (170, 190, 220), 0);
    }
    out
}

// ───────────────────────────── HUD ─────────────────────────────

fn glass(r: &mut RgbRaster, cx: u16, cy: u16, cw: u16, ch: u16, alpha: f32) {
    r.round_rect(
        cx as i32,
        cy as i32 * 2,
        cw as i32,
        ch as i32 * 2,
        2.5,
        (5, 9, 20),
        alpha,
    );
}

fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for word in text.split_whitespace() {
        if !cur.is_empty() && cur.chars().count() + 1 + word.chars().count() > width {
            lines.push(std::mem::take(&mut cur));
        }
        if !cur.is_empty() {
            cur.push(' ');
        }
        cur.push_str(word);
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

/// Lay a plot's glyphs over a scene surface, taking each glyph's background from the
/// scene beneath it. Blank plot cells are skipped so the glass panel shows through.
fn overlay(dst: &mut Surface, src: &Surface, ox: u16, oy: u16) {
    for y in 0..src.height {
        for x in 0..src.width {
            let Some(cell) = src.get(x, y) else { continue };
            if cell.is_continuation || cell.glyph.is_empty() || cell.glyph.grapheme == " " {
                continue;
            }
            let (r, g, b) = dst.cell_rgb(ox + x, oy + y);
            let mut c = cell.clone();
            c.style.bg = Some(Color::Rgb(r, g, b));
            dst.set_cell(ox + x, oy + y, c);
        }
    }
}

fn anemometer_plot(rig: &Rig, w: u16, h: u16, mode: SubcellGlyphMode) -> Option<Surface> {
    const N: usize = 220;
    let now = rig.s;
    let all: Vec<(f64, f64)> = (0..=N)
        .map(|k| {
            let s = k as f64 / N as f64;
            (s * FLIGHT_MIN, wind_measured_ms(s, rig.bearing) * KT_PER_MS)
        })
        .collect();
    let mut past: Vec<(f64, f64)> = all
        .iter()
        .copied()
        .filter(|p| p.0 <= now * FLIGHT_MIN)
        .collect();
    past.push((
        now * FLIGHT_MIN,
        wind_measured_ms(now, rig.bearing) * KT_PER_MS,
    ));
    let spec = PlotSpec::new(
        AxisSpec::new(AxisScale::Linear, "flight time").unit("min"),
        AxisSpec::new(AxisScale::Linear, "wind").unit("kt"),
    )
    .title("ANEMOMETER")
    .series(Series::line(all).color((64, 86, 110)))
    .series(Series::line(past).color((90, 255, 225)))
    .annotate(Annotation::HLine {
        y: 137.0,
        color: (150, 52, 56),
    })
    .annotate(Annotation::HLine {
        y: 96.0,
        color: (160, 106, 48),
    })
    .annotate(Annotation::VLine {
        x: now * FLIGHT_MIN,
        color: (255, 230, 120),
    });
    let view = PlotView::new(
        FiniteRange::new(0.0, FLIGHT_MIN)?,
        FiniteRange::new(0.0, 180.0)?,
    );
    plot::plot(&spec, &view, Rect::new(0, 0, w, h), mode)
        .ok()
        .map(|(surface, _)| surface)
}

fn fmt_clock(edit: f32) -> String {
    format!("t {:5.1} / {:.1} s", edit, film().duration())
}

/// Baked HUD over the world. Returns the finished surface.
#[allow(clippy::too_many_arguments)]
fn compose_hud(
    mut scene: RgbRaster,
    rig: &Rig,
    edit: f32,
    nav: Nav,
    (w, h): (u16, u16),
    mono: bool,
    labels: &[Label],
    inset: Option<(Surface, f32)>,
) -> Surface {
    let tl = film();
    let cue = tl.top(edit);
    let act = cue.as_ref().map(|c| *c.payload).unwrap_or(Act::Reveal);
    let big = w >= 100 && h >= 30;
    let mid = w >= 64 && h >= 20;
    let tel = telemetry(rig.s, rig.bearing);

    // Glass first (raster domain), then text (cell domain).
    let wide = w >= 80;
    let cap_w = if wide {
        (w.saturating_sub(34)).clamp(20, 64)
    } else {
        w.saturating_sub(2).max(10)
    };
    let cap_lines = wrap(act.caption(), cap_w as usize - 2);
    let cap_h = 2 + cap_lines.len() as u16;
    glass(&mut scene, 1, 0, cap_w, cap_h, 0.62);
    if wide {
        glass(&mut scene, w - 30, 0, 29, 3, 0.62);
    }
    let (tel_w, tel_h) = if big { (42, 10) } else { (34, 7) };
    let tel_y = h.saturating_sub(3 + tel_h);
    let revealing = act == Act::Reveal;
    let show_tel = mid && tel_y > cap_h + 1 && (big || !revealing);
    if show_tel {
        glass(&mut scene, 1, tel_y, tel_w, tel_h, 0.66);
    }
    let (plot_w, plot_h) = (50u16, 13u16);
    let plot_x = w.saturating_sub(plot_w + 1);
    let plot_y = h.saturating_sub(3 + plot_h);
    let show_plot = big && plot_y > 4 && plot_x > tel_w + 4;
    if show_plot {
        glass(&mut scene, plot_x, plot_y, plot_w, plot_h, 0.66);
    }

    // A quiet strip behind the key help so it stays legible over bright cloud.
    glass(&mut scene, 0, h.saturating_sub(1), w, 1, 0.72);

    // Scrub bar: pixel row pair at cell row h-2.
    let bar_y = h.saturating_sub(2);
    let total = tl.duration().max(0.001);
    let (bx0, bx1) = (2i32, w as i32 - 2);
    let bar_px = |t: f32| bx0 + ((bx1 - bx0) as f32 * (t / total)) as i32;
    for cue in tl.cues() {
        let shade = if cue.payload == act { 70 } else { 34 };
        for x in bar_px(cue.start)..bar_px(cue.end()) - 1 {
            for dy in 0..2 {
                scene.set(x, bar_y as i32 * 2 + dy, (shade, shade + 14, shade + 40));
            }
        }
    }
    let head = bar_px(edit.min(total));
    for dy in 0..2 {
        scene.set(head, bar_y as i32 * 2 + dy, (255, 230, 120));
    }

    let mut surface = if mono {
        scene.to_mono_surface()
    } else {
        scene.to_surface()
    };

    for (x, y, text, color) in labels {
        surface.bake_text(*x, *y, text, *color, false);
    }

    // Captions.
    surface.bake_text(3, 0, act.title(), (255, 232, 140), true);
    for (i, line) in cap_lines.iter().enumerate() {
        surface.bake_text(3, 1 + i as u16, line, (206, 220, 238), false);
    }
    if wide {
        surface.bake_text(w - 28, 0, "EYEWALL / HALCYON-7", (170, 200, 240), true);
        surface.bake_text(w - 28, 1, &fmt_clock(edit), (255, 232, 140), false);
        let basis = if rig.m < 0.02 {
            "basis: plan (x, z)".to_string()
        } else if rig.m > 0.98 {
            "basis: sheet (ln r, θ)".to_string()
        } else {
            format!("basis: unrolling {:3.0}%", rig.m * 100.0)
        };
        surface.bake_text(w - 28, 2, &basis, (150, 230, 215), false);
    }

    // Telemetry.
    if show_tel {
        let kt = tel.wind_kt;
        let rows = [
            ("HALCYON-7  telemetry".to_string(), (170, 200, 240), true),
            (
                format!(
                    "range   {:6.1} km   {:+6.1} km vs RMW",
                    tel.r_km,
                    tel.r_km - RMAX
                ),
                (206, 220, 238),
                false,
            ),
            (
                format!(
                    "alt     {:6.1} km   top {:5.1} km",
                    tel.top_km + SAT_CLEAR_KM,
                    tel.top_km
                ),
                (206, 220, 238),
                false,
            ),
            (
                format!("wind    {:6.0} kt   {}", kt, category(kt)),
                (90, 255, 225),
                true,
            ),
            (
                format!("p (retrieved)  {:6.1} hPa", tel.p_est),
                (255, 230, 150),
                false,
            ),
            (
                format!("p (model)      {:6.1} hPa", tel.p_true),
                (170, 180, 200),
                false,
            ),
            (
                format!(
                    "Tb {:5.1} K   rain band {:3.0}%",
                    tel.tb_k,
                    tel.band * 100.0
                ),
                (206, 220, 238),
                false,
            ),
            (
                format!(
                    "entry bearing {:+4.0} deg  z x{:.1}",
                    nav.bearing.to_degrees(),
                    VEX * KM_PER_UNIT
                ),
                (150, 165, 190),
                false,
            ),
            (
                "fictional scale; heights exaggerated".to_string(),
                (120, 134, 160),
                false,
            ),
        ];
        let take = if big { rows.len() } else { 5 };
        for (i, (text, color, bold)) in rows.iter().take(take).enumerate() {
            let clipped: String = text.chars().take(tel_w as usize - 3).collect();
            surface.bake_text(3, tel_y + 1 + i as u16, &clipped, *color, *bold);
        }
    }
    if show_plot {
        let mode = if mono {
            SubcellGlyphMode::Ascii
        } else {
            SubcellGlyphMode::Braille2x4
        };
        if let Some(p) = anemometer_plot(rig, plot_w - 2, plot_h - 2, mode) {
            overlay(&mut surface, &p, plot_x + 1, plot_y + 1);
        }
    }

    // Scrub labels.
    for cue in tl.cues() {
        let mid_x = (bar_px(cue.start) + bar_px(cue.end())) / 2;
        let label = cue.payload.short();
        surface.bake_text(
            (mid_x - label.len() as i32 / 2).max(0) as u16,
            bar_y,
            label,
            (225, 235, 250),
            cue.payload == act,
        );
    }
    if h >= 4 {
        let help = if w >= 100 {
            "arrows orbit  +/- zoom  a/d steer  space pause  , . seek  [ ] 5s  1-6 act  0 restart  r reset  q quit".to_string()
        } else {
            format!("{}  space  , . [ ]  q", fmt_clock(edit))
        };
        let clipped: String = help.chars().take(w as usize - 2).collect();
        surface.bake_text(1, h - 1, &clipped, (130, 146, 172), false);
    }

    // Inset: the other basis, shown while the main view is the eye.
    if let Some((inset, wipe)) = inset {
        let (iw, ih) = (inset.width, inset.height);
        let ix = w.saturating_sub(iw + 2);
        let iy = 4.min(h.saturating_sub(ih));
        // Wipe in from the top edge so the second basis arrives rather than pops.
        let shown = ((ih as f32) * wipe.clamp(0.0, 1.0)).round() as u16;
        if shown > 0 {
            surface.blit_transparent_clipped(
                &inset,
                ix as i32,
                iy as i32,
                Rect::new(ix, iy, iw, shown),
            );
            surface.bake_text(
                ix + 1,
                iy,
                " SAME MESH · (ln r, bearing) sheet ",
                (255, 232, 140),
                true,
            );
        }
    }

    // The reveal card.
    if let Some(c) = cue.filter(|c| *c.payload == Act::Reveal) {
        let fade = (c.local / 1.5).clamp(0.0, 1.0);
        if fade > 0.0 && w >= 60 && h >= 18 {
            reveal_card(&mut surface, &tel, w, h, c.local, fade);
        }
    }
    surface
}

fn reveal_card(surface: &mut Surface, tel: &Telem, w: u16, h: u16, local: f32, fade: f32) {
    let delta = tel.p_est - tel.p_true;
    let lines: [(String, (u8, u8, u8), bool); 6] = [
        (
            format!(
                "EYE REACHED   r {:.1} km   wind {:.0} kt   {}",
                tel.r_km,
                tel.wind_kt,
                category(tel.wind_kt)
            ),
            (255, 232, 140),
            true,
        ),
        (
            format!(
                "pressure retrieved from the wind trace   {:.0} hPa",
                tel.p_est
            ),
            (90, 255, 225),
            false,
        ),
        (
            format!(
                "model truth                              {:.0} hPa",
                tel.p_true
            ),
            (190, 200, 220),
            false,
        ),
        (
            format!(
                "error {:+.0} hPa: rain bands break gradient-wind balance",
                delta
            ),
            (170, 180, 205),
            false,
        ),
        (String::new(), (0, 0, 0), false),
        (
            "ONE SPIRAL. Every pulse was a stripe crossing.".to_string(),
            (255, 255, 255),
            true,
        ),
    ];
    let cw = 60u16.min(w.saturating_sub(4));
    let cx = 2u16;
    let cy = 7u16.min(h.saturating_sub(lines.len() as u16 + 2));
    let shown = ((local - 0.8) / 0.6).max(0.0) as usize + 1;
    // Card backing: dim the cells beneath by rewriting their colours.
    for y in cy..cy + lines.len() as u16 + 2 {
        for x in cx..cx + cw {
            let (r, g, b) = surface.cell_rgb(x, y);
            let k = 0.35 + 0.65 * (1.0 - fade);
            let dim = |v: u8| (v as f32 * k) as u8;
            let _ = surface.set_cell(
                x,
                y,
                Cell::new(
                    Glyph::space(),
                    Style::new().bg(Color::Rgb(dim(r), dim(g), dim(b))),
                ),
            );
        }
    }
    for (i, (text, color, bold)) in lines.iter().enumerate() {
        if i >= shown {
            break;
        }
        let clipped: String = text.chars().take(cw as usize - 4).collect();
        surface.bake_text(cx + 2, cy + 1 + i as u16, &clipped, *color, *bold);
    }
}

// ───────────────────────────── the frame: f(edit, nav) ─────────────────────────────

fn frame(world: &World, edit: f32, nav: Nav, w: u16, h: u16, mono: bool) -> Surface {
    let (w, h) = (w.max(8), h.max(6));
    // The last instant belongs to the last cue (cues are half-open).
    let edit = edit.clamp(0.0, film().duration() - 1e-3);
    let rig = rig_at(edit, nav);
    let mut rz = Rasterizer::new(w, h * 2);
    draw_world(&mut rz, world, &rig);

    // During the reveal, the same mesh is shown in its other basis, inset.
    let reveal_local = film()
        .top(edit)
        .filter(|c| *c.payload == Act::Reveal)
        .map(|c| c.local);
    let inset = reveal_local.filter(|_| w >= 90 && h >= 26).map(|local| {
        let (iw, ih) = (58u16, 17u16);
        // Same camera as the sheet act, but the satellite is wherever the main view has it.
        let mut sheet = rig_at(
            45.0,
            Nav {
                bearing: nav.bearing,
                zoom: -0.3,
                ..Nav::default()
            },
        );
        sheet.sat = track_pos(rig.s, 1.0, rig.bearing);
        let ahead = track_pos((rig.s + 0.004).min(1.0), 1.0, rig.bearing);
        let behind = track_pos((rig.s - 0.004).max(0.0), 1.0, rig.bearing);
        sheet.heading = ahead.minus(behind).normalize();
        sheet.s = rig.s;
        let mut small = Rasterizer::new(iw, ih * 2);
        draw_world(&mut small, world, &sheet);
        let ease = (local / 1.4).clamp(0.0, 1.0);
        (small.raster.to_surface(), ease * ease * (3.0 - 2.0 * ease))
    });
    let labels = world_labels(&rz, &rig, w, h);
    compose_hud(rz.raster, &rig, edit, nav, (w, h), mono, &labels, inset)
}

/// Quick text rendering of a frame for terminals-less inspection: half-block cells
/// become a luminance ramp, everything else prints as itself.
fn preview(surface: &Surface) -> Vec<String> {
    const RAMP: &[u8] = b" .:-=+*#%@";
    let mut s = surface.clone();
    for y in 0..s.height {
        for x in 0..s.width {
            let (is_block, lum) = match s.get(x, y) {
                Some(c) if c.glyph.grapheme == "\u{2580}" => {
                    let (r, g, b) = s.cell_rgb(x, y);
                    (
                        true,
                        (0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32) / 255.0,
                    )
                }
                _ => (false, 0.0),
            };
            if is_block {
                let ch = RAMP
                    [((lum.sqrt() * (RAMP.len() - 1) as f32).round() as usize).min(RAMP.len() - 1)];
                let _ = s.set_cell(x, y, Cell::new(Glyph::from_char(ch as char), Style::new()));
            }
        }
    }
    s.to_visible_lines()
}

// ───────────────────────────── headless capture ─────────────────────────────

fn frame_bytes(world: &World, edit: f32, nav: Nav, w: u16, h: u16, mono: bool) -> Vec<u8> {
    let depth = if mono {
        ColorDepth::Mono
    } else {
        ColorDepth::TrueColor
    };
    let env = UiEnvironment {
        width: w,
        height: h,
        color_depth: depth,
        ..UiEnvironment::default()
    };
    let element = screen::<Msg>()
        .child(raster::<Msg>(frame(world, edit, nav, w, h, mono)).grow(1.0))
        .height(h);
    let mut rt = UiRuntime::new(skins::BLACK_ICE);
    let compiled = rt
        .frame(&element, env, Duration::from_secs_f32(edit.max(0.0)))
        .expect("frame lowers");
    let mut ctx = Context::headless(RenderMode::Fullscreen, w, h);
    ctx.set_color_depth(depth);
    ctx.set_root(compiled.node);
    ctx.render_now().expect("headless render");
    ctx.rendered_bytes().to_vec()
}

// ───────────────────────────── app ─────────────────────────────

#[derive(Clone)]
enum Msg {}

struct Model {
    world: World,
    edit: f32,
    playing: bool,
    last: Option<Duration>,
    nav: Nav,
}

impl Model {
    fn new() -> Self {
        Model {
            world: World::new(),
            edit: 0.0,
            playing: true,
            last: None,
            nav: Nav::default(),
        }
    }

    fn seek(&mut self, t: f32) {
        self.edit = t.clamp(0.0, film().duration());
    }

    fn jump_to_act(&mut self, index: usize) {
        if let Some(cue) = film().cues().get(index) {
            self.seek(cue.start);
        }
    }
}

fn view(m: &Model, cx: &BuildCx) -> Element<Msg> {
    let (w, h) = (cx.environment.width, cx.environment.height);
    let mono = cx.environment.color_depth == ColorDepth::Mono;
    screen::<Msg>().child(raster::<Msg>(frame(&m.world, m.edit, m.nav, w, h, mono)).grow(1.0))
}

fn update(m: &mut Model, event: AppEvent<Msg>) -> Control {
    match event {
        AppEvent::Tick(now) => {
            if let Some(last) = m.last {
                let dt = now.saturating_sub(last).as_secs_f32().min(0.25);
                if m.playing {
                    m.seek(m.edit + dt);
                }
            }
            m.last = Some(now);
        }
        AppEvent::Input(Event::Key(key)) => {
            let ctrl_c =
                key.code == KeyCode::Char('c') && key.modifiers.contains(KeyModifiers::CONTROL);
            match key.code {
                _ if ctrl_c => return Control::Quit,
                KeyCode::Char('q') | KeyCode::Char('Q') | KeyCode::Esc => return Control::Quit,
                KeyCode::Left => m.nav.yaw -= 0.12,
                KeyCode::Right => m.nav.yaw += 0.12,
                KeyCode::Up => m.nav.pitch += 0.08,
                KeyCode::Down => m.nav.pitch -= 0.08,
                KeyCode::Char('+') | KeyCode::Char('=') => m.nav.zoom -= 0.10,
                KeyCode::Char('-') | KeyCode::Char('_') => m.nav.zoom += 0.10,
                KeyCode::Char('a') | KeyCode::Char('A') => m.nav.bearing -= 0.2,
                KeyCode::Char('d') | KeyCode::Char('D') => m.nav.bearing += 0.2,
                KeyCode::Char(' ') => m.playing = !m.playing,
                KeyCode::Char(',') => m.seek(m.edit - 0.5),
                KeyCode::Char('.') => m.seek(m.edit + 0.5),
                KeyCode::Char('[') => m.seek(m.edit - 5.0),
                KeyCode::Char(']') => m.seek(m.edit + 5.0),
                KeyCode::Char('0') | KeyCode::Home => {
                    m.seek(0.0);
                    m.playing = true;
                }
                KeyCode::Char('r') | KeyCode::Char('R') => {
                    m.nav = Nav {
                        bearing: m.nav.bearing,
                        ..Nav::default()
                    }
                }
                KeyCode::Char(c @ '1'..='6') => m.jump_to_act(c as usize - '1' as usize),
                _ => {}
            }
            m.nav.pitch = m.nav.pitch.clamp(-0.8, 0.8);
            m.nav.zoom = m.nav.zoom.clamp(-1.2, 1.2);
        }
        _ => {}
    }
    Control::Continue
}

fn parse_opts(args: &[String]) -> (Nav, bool, Vec<String>) {
    let mut nav = Nav::default();
    let mut mono = false;
    let mut rest = Vec::new();
    for a in args {
        if a == "--mono" {
            mono = true;
        } else if let Some(v) = a.strip_prefix("--yaw=") {
            nav.yaw = v.parse().unwrap_or(0.0);
        } else if let Some(v) = a.strip_prefix("--pitch=") {
            nav.pitch = v.parse().unwrap_or(0.0);
        } else if let Some(v) = a.strip_prefix("--zoom=") {
            nav.zoom = v.parse().unwrap_or(0.0);
        } else if let Some(v) = a.strip_prefix("--bearing=") {
            nav.bearing = v.parse().unwrap_or(0.0);
        } else {
            rest.push(a.clone());
        }
    }
    (nav, mono, rest)
}

fn main() -> io::Result<()> {
    let raw: Vec<String> = std::env::args().skip(1).collect();
    let (nav, mono, args) = parse_opts(&raw);
    let num = |i: usize, default: f32| args.get(i).and_then(|s| s.parse().ok()).unwrap_or(default);
    match args.first().map(String::as_str) {
        Some("at") => {
            let (t, w, h) = (num(1, 0.0), num(2, 120.0) as u16, num(3, 40.0) as u16);
            let world = World::new();
            for line in preview(&frame(&world, t, nav, w, h, mono)) {
                println!("{line}");
            }
            let tel = telemetry(rig_at(t, nav).s, nav.bearing as f64);
            println!(
                "t={t:.2} s={:.3} r={:.1}km wind={:.1}kt p_est={:.1} p_true={:.1}",
                rig_at(t, nav).s,
                tel.r_km,
                tel.wind_kt,
                tel.p_est,
                tel.p_true
            );
            Ok(())
        }
        Some("ans") => {
            // One truecolor ANSI frame to a file: the colour-accurate single-frame path.
            let t = num(1, 0.0);
            let path = args
                .get(2)
                .cloned()
                .unwrap_or_else(|| "frame.ans".to_string());
            let (w, h) = (num(3, 120.0) as u16, num(4, 36.0) as u16);
            std::fs::write(&path, frame_bytes(&World::new(), t, nav, w, h, mono))?;
            println!("weather_satellite: frame at {t:.2}s -> {path} ({w}x{h})");
            Ok(())
        }
        Some("seq") => {
            let dir = args.get(1).cloned().unwrap_or_else(|| "frames".to_string());
            let (w, h, fps) = (num(2, 120.0) as u16, num(3, 36.0) as u16, num(4, 20.0));
            let world = World::new();
            std::fs::create_dir_all(&dir)?;
            let total = film().duration();
            let (mut n, mut t) = (0u32, 0.0f32);
            while t < total {
                std::fs::write(
                    format!("{dir}/frame_{n:04}.ans"),
                    frame_bytes(&world, t, nav, w, h, mono),
                )?;
                n += 1;
                t = n as f32 / fps;
            }
            println!(
                "weather_satellite: {n} frames -> {dir} ({w}x{h}, {total:.1}s show at {fps} fps)"
            );
            Ok(())
        }
        _ => {
            App::fullscreen()
                .skin(skins::BLACK_ICE)
                .fps(30)
                .run(Model::new(), update, view)?;
            Ok(())
        }
    }
}

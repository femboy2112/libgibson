//! CPU renderer shared by native windows and offscreen hosts.

use cosmic_text::{
    Attrs, Buffer, Color, Cursor, Edit, Editor, Family, FontSystem, Metrics, Shaping, SwashCache,
    Weight, Wrap,
};
use gibson::node::FitIntent;
use gibson::raster::{downscale_area, RgbaRaster};
use gibson::ui::native::layout::{
    arrange, intersect, LayoutMetrics, PlacedNode, PlacedText, TextRole, TextWidth,
};
use gibson::ui::native::{LogicalRect, NativeHitMap, NativeKind, NativeScene};
use gibson::ui::{ControlAppearance, Emphasis, Key, Tone};
use std::error::Error;

const MAX_PIXELS: u64 = 12_000_000;
const MAX_TEXT_BYTES: usize = 16_384;

/// RGB colors supplied by the application theme. The renderer uses semantic
/// roles to choose colors and never examines application identifiers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub background: u32,
    pub surface: u32,
    pub border: u32,
    pub selected: u32,
    pub accent: u32,
    pub foreground: u32,
    pub subdued: u32,
    pub warning: u32,
    pub danger: u32,
    pub success: u32,
}

impl Default for Palette {
    fn default() -> Self {
        Self {
            background: 0x171a20,
            surface: 0x22272f,
            border: 0x535e6c,
            selected: 0x314b60,
            accent: 0xa3d7ff,
            foreground: 0xf3f5f8,
            subdued: 0xc3cbd7,
            warning: 0xffd996,
            danger: 0xffb5b2,
            success: 0xa3e5b9,
        }
    }
}

impl Palette {
    pub fn high_contrast() -> Self {
        Self {
            background: 0x000000,
            surface: 0x101010,
            border: 0xcacaca,
            selected: 0x00385a,
            accent: 0x7bd7ff,
            foreground: 0xffffff,
            subdued: 0xe5e5e5,
            ..Self::default()
        }
    }
}

/// The caller retains the RGB buffer. Its dimensions are physical pixels and
/// the scale maps them to device-independent logical layout units.
pub struct Framebuffer<'a> {
    pub pixels: &'a mut [u32],
    pub width: u32,
    pub height: u32,
    pub scale: f64,
}

pub struct SoftwareRenderer {
    fonts: FontSystem,
    glyphs: SwashCache,
    heading_style: HeadingStyle,
}

/// Treatment of semantic headings in both measurement and drawing.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HeadingStyle {
    #[default]
    Standard,
    SansDisplay,
    SerifDisplay,
}

impl Default for SoftwareRenderer {
    fn default() -> Self {
        Self {
            fonts: FontSystem::new(),
            glyphs: SwashCache::new(),
            heading_style: HeadingStyle::Standard,
        }
    }
}

impl SoftwareRenderer {
    pub fn set_heading_style(&mut self, style: HeadingStyle) {
        self.heading_style = style;
    }

    pub fn render(
        &mut self,
        framebuffer: Framebuffer<'_>,
        scene: &NativeScene<'_>,
        focus: Option<&Key>,
        palette: Palette,
    ) -> Result<NativeHitMap, Box<dyn Error>> {
        self.render_with_focus(framebuffer, scene, palette, |_| focus)
    }

    /// Let the host resolve focus against the same geometry that will be drawn.
    pub(crate) fn render_with_focus<'focus>(
        &mut self,
        framebuffer: Framebuffer<'_>,
        scene: &NativeScene<'_>,
        palette: Palette,
        focus: impl FnOnce(&NativeHitMap) -> Option<&'focus Key>,
    ) -> Result<NativeHitMap, Box<dyn Error>> {
        let count = u64::from(framebuffer.width) * u64::from(framebuffer.height);
        validate_dimensions(framebuffer.width, framebuffer.height, framebuffer.scale)?;
        if count != framebuffer.pixels.len() as u64 {
            return Err("invalid dimensions, scale, or storage for software framebuffer".into());
        }
        let logical = |pixels| (f64::from(pixels) / framebuffer.scale).floor() as u32;
        let viewport = (logical(framebuffer.width), logical(framebuffer.height));
        let list = arrange(
            scene,
            viewport,
            LayoutMetrics::default(),
            |role, text, width| {
                let buffer = shape(&mut self.fonts, self.heading_style, role, text, width, 1.0);
                buffer
                    .layout_runs()
                    .fold((0.0_f32, 0.0_f32), |(width, height), run| {
                        // Round outward before flexbox rounds coordinates.
                        // Keep the full run on its measured line.
                        (
                            width.max(run.line_w.ceil()),
                            height.max((run.line_top + run.line_height).ceil()),
                        )
                    })
            },
        )?;
        let map = list.hit_map()?;
        let focus = focus(&map);
        framebuffer.pixels.fill(palette.background);
        let mut canvas = Canvas {
            buffer: framebuffer,
            renderer: self,
            palette,
        };
        for item in list.items() {
            canvas.paint(item, focus);
        }
        Ok(map)
    }
}

pub(crate) fn validate_dimensions(
    width: u32,
    height: u32,
    scale: f64,
) -> Result<(), Box<dyn Error>> {
    let count = u64::from(width) * u64::from(height);
    if count == 0 || count > MAX_PIXELS || !(0.25..=8.0).contains(&scale) {
        return Err("invalid dimensions or scale for software framebuffer".into());
    }
    Ok(())
}

fn shape(
    fonts: &mut FontSystem,
    heading_style: HeadingStyle,
    role: TextRole,
    text: &str,
    width: TextWidth,
    scale: f32,
) -> Buffer {
    let (size, line_height, family, weight) = match role {
        TextRole::Heading => match heading_style {
            HeadingStyle::Standard => (24.0, 31.0, Family::SansSerif, Weight::SEMIBOLD),
            HeadingStyle::SansDisplay => (32.0, 40.0, Family::SansSerif, Weight::SEMIBOLD),
            HeadingStyle::SerifDisplay => (34.0, 42.0, Family::Serif, Weight::NORMAL),
        },
        TextRole::Code => (14.0, 21.0, Family::Monospace, Weight::NORMAL),
        TextRole::Control => (15.0, 21.0, Family::SansSerif, Weight::MEDIUM),
        TextRole::Editor | TextRole::Body => (16.0, 24.0, Family::SansSerif, Weight::NORMAL),
        TextRole::Status => (14.0, 20.0, Family::SansSerif, Weight::NORMAL),
    };
    let mut buffer = Buffer::new(fonts, Metrics::new(size * scale, line_height * scale));
    let width = match width {
        TextWidth::Intrinsic => None,
        TextWidth::MinContent => Some(1.0),
        TextWidth::Wrapped(width) => Some((width * scale).max(1.0)),
    };
    buffer.set_wrap(
        fonts,
        if width.is_none() {
            Wrap::None
        } else {
            Wrap::WordOrGlyph
        },
    );
    buffer.set_size(fonts, width, None);
    let text = if text.len() > MAX_TEXT_BYTES {
        let mut end = MAX_TEXT_BYTES;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        std::borrow::Cow::Owned(format!("{}…", &text[..end]))
    } else {
        std::borrow::Cow::Borrowed(text)
    };
    buffer.set_text(
        fonts,
        &text,
        &Attrs::new().family(family).weight(weight),
        Shaping::Advanced,
    );
    buffer
}

struct Canvas<'a, 'r> {
    buffer: Framebuffer<'a>,
    renderer: &'r mut SoftwareRenderer,
    palette: Palette,
}

impl Canvas<'_, '_> {
    fn paint(&mut self, item: &PlacedNode<'_, '_>, focus: Option<&Key>) {
        let p = self.palette;
        let node = item.node;
        let focused = !node.disabled && focus.is_some() && node.key.as_ref() == focus;
        let control = matches!(
            node.kind,
            NativeKind::Button(_) | NativeKind::Choice(_) | NativeKind::Toggle(_)
        );
        let primary =
            control && !node.disabled && node.control_appearance == ControlAppearance::Primary;
        if let Some(bounds) = item.backdrop {
            self.fill(bounds, 0x000000, 174);
        }
        match node.kind {
            NativeKind::Modal(_)
            | NativeKind::Panel(_)
            | NativeKind::Input(..)
            | NativeKind::TextArea(..)
            | NativeKind::Button(_)
            | NativeKind::Choice(_)
            | NativeKind::Toggle(_) => {
                let quiet = control && node.control_appearance == ControlAppearance::Quiet;
                if primary {
                    self.fill(item.clip, p.accent, 255);
                } else if quiet {
                    if node.selected {
                        self.fill(item.clip, p.selected, 255);
                    }
                } else {
                    let fill = if node.selected { p.selected } else { p.surface };
                    self.fill(item.clip, fill, 255);
                }
                if node.error.is_some() {
                    self.border(item.bounds, item.clip, p.danger, 1);
                } else if !quiet && !primary {
                    self.border(item.bounds, item.clip, p.border, 1);
                }
            }
            NativeKind::Divider => self.fill(item.clip, p.border, 255),
            NativeKind::Image(source, fit) => self.image(item.bounds, item.clip, source, fit),
            _ => {}
        }
        if let Some(label) = &item.label {
            let color = if primary {
                contrasting_ink(p.accent)
            } else if node.disabled {
                p.subdued
            } else {
                match node.tone {
                    Tone::Accent => p.accent,
                    Tone::Warning => p.warning,
                    Tone::Danger => p.danger,
                    Tone::Success => p.success,
                    _ if matches!(node.emphasis, Emphasis::Faint | Emphasis::Muted) => p.subdued,
                    _ if label.role == TextRole::Status => p.subdued,
                    _ => p.foreground,
                }
            };
            self.text(label, item.clip, color, focused);
        }
        if focused {
            self.border(
                item.bounds,
                item.clip,
                if primary {
                    contrasting_ink(p.accent)
                } else {
                    p.accent
                },
                2,
            );
        }
    }

    fn border(&mut self, r: LogicalRect, clip: LogicalRect, color: u32, thickness: u32) {
        let width = thickness.min(r.width);
        let height = thickness.min(r.height);
        for edge in [
            LogicalRect { height, ..r },
            LogicalRect {
                y: r.y + (r.height - height) as i32,
                height,
                ..r
            },
            LogicalRect { width, ..r },
            LogicalRect {
                x: r.x + (r.width - width) as i32,
                width,
                ..r
            },
        ] {
            self.fill(intersect(edge, clip), color, 255);
        }
    }

    fn fill(&mut self, bounds: LogicalRect, rgb: u32, alpha: u8) {
        let (x, y, r, b) = self.clipped(bounds);
        for row in y..b {
            let offset = row as usize * self.buffer.width as usize;
            let pixels = &mut self.buffer.pixels[offset + x as usize..offset + r as usize];
            if alpha == 255 {
                pixels.fill(rgb);
            } else {
                for pixel in pixels {
                    *pixel = blend(*pixel, rgb, alpha);
                }
            }
        }
    }

    fn physical(&self, coordinate: i64) -> i32 {
        (coordinate as f64 * self.buffer.scale).round() as i32
    }

    fn clipped(&self, bounds: LogicalRect) -> (u32, u32, u32, u32) {
        let x = |value| self.physical(value).clamp(0, self.buffer.width as i32) as u32;
        let y = |value| self.physical(value).clamp(0, self.buffer.height as i32) as u32;
        let (left, top) = (i64::from(bounds.x), i64::from(bounds.y));
        (
            x(left),
            y(top),
            x(left + i64::from(bounds.width)),
            y(top + i64::from(bounds.height)),
        )
    }

    fn text(&mut self, label: &PlacedText<'_>, clip: LogicalRect, rgb: u32, focused: bool) {
        let bounds = label.bounds;
        let clip = self.clipped(intersect(bounds, clip));
        if clip.0 == clip.2 || clip.1 == clip.3 {
            return;
        }
        let origin = (
            self.physical(i64::from(bounds.x)),
            self.physical(i64::from(bounds.y)),
        );
        let renderer = &mut self.renderer;
        let width = if label.caret.is_some() {
            TextWidth::Intrinsic
        } else {
            TextWidth::Wrapped(bounds.width as f32)
        };
        let mut layout = shape(
            &mut renderer.fonts,
            renderer.heading_style,
            label.role,
            &label.text,
            width,
            self.buffer.scale as f32,
        );
        if label.caret.is_some() {
            layout.set_tab_width(&mut renderer.fonts, 4);
        }
        let (red, green, blue) = channels(rgb);
        let color = Color::rgb(red, green, blue);
        let draw = |x: i32, y: i32, w: u32, h: u32, color: Color| {
            let rgb = pack(color.r(), color.g(), color.b());
            for row in
                (origin.1 + y).max(clip.1 as i32)..(origin.1 + y + h as i32).min(clip.3 as i32)
            {
                let offset = row as usize * self.buffer.width as usize;
                for col in
                    (origin.0 + x).max(clip.0 as i32)..(origin.0 + x + w as i32).min(clip.2 as i32)
                {
                    let target = &mut self.buffer.pixels[offset + col as usize];
                    *target = blend(*target, rgb, color.a());
                }
            }
        };
        if let Some((line, byte)) = label.caret.filter(|_| focused) {
            let mut editor = Editor::new(layout);
            editor.set_cursor(Cursor::new(line, byte));
            let (r, g, b) = channels(self.palette.accent);
            editor.draw(
                &mut renderer.fonts,
                &mut renderer.glyphs,
                color,
                Color::rgb(r, g, b),
                color,
                color,
                draw,
            );
        } else {
            layout.draw(&mut renderer.fonts, &mut renderer.glyphs, color, draw);
        }
    }

    fn image(
        &mut self,
        bounds: LogicalRect,
        clip: LogicalRect,
        source: &RgbaRaster,
        fit: FitIntent,
    ) {
        let left = self.physical(i64::from(bounds.x));
        let top = self.physical(i64::from(bounds.y));
        let width = self.physical(i64::from(bounds.x) + i64::from(bounds.width)) - left;
        let height = self.physical(i64::from(bounds.y) + i64::from(bounds.height)) - top;
        let (sw, sh) = (f64::from(source.width()), f64::from(source.height()));
        if width <= 0 || height <= 0 || sw == 0.0 || sh == 0.0 {
            return;
        }
        let x_scale = f64::from(width) / sw;
        let y_scale = f64::from(height) / sh;
        let (ratio, focus) = match fit {
            FitIntent::Cover => (x_scale.max(y_scale), (0.5, 0.5)),
            FitIntent::PortraitCrop { focus } => (
                x_scale.max(y_scale),
                (unit_position(focus.0), unit_position(focus.1)),
            ),
            _ => (x_scale.min(y_scale), (0.5, 0.5)),
        };
        let size = ((sw * ratio).round().max(1.0), (sh * ratio).round().max(1.0));
        let shift = |available: i32, scaled: f64, point: f64| {
            let delta = f64::from(available) - scaled;
            if delta >= 0.0 {
                delta / 2.0
            } else {
                (f64::from(available) / 2.0 - scaled * point).clamp(delta, 0.0)
            }
        };
        let x = f64::from(left) + shift(width, size.0, focus.0).round();
        let y = f64::from(top) + shift(height, size.1, focus.1).round();
        let (clip_x, clip_y, clip_right, clip_bottom) = self.clipped(clip);
        let right = (x + size.0).min(f64::from(clip_right)) as i32;
        let bottom = (y + size.1).min(f64::from(clip_bottom)) as i32;
        let resized;
        let source = if ratio < 1.0 {
            resized = downscale_area(source, size.0 as u16, size.1 as u16);
            &resized
        } else {
            source
        };
        let sw = usize::from(source.width());
        let sh = usize::from(source.height());
        for row in (y.max(f64::from(clip_y)) as i32)..bottom {
            let sample_row = (((f64::from(row) - y) * sh as f64 / size.1) as usize).min(sh - 1);
            let output = row as usize * self.buffer.width as usize;
            for col in (x.max(f64::from(clip_x)) as i32)..right {
                let sample_col = (((f64::from(col) - x) * sw as f64 / size.0) as usize).min(sw - 1);
                let [r, g, b, a] = source.pixels()[sample_row * sw + sample_col];
                let target = &mut self.buffer.pixels[output + col as usize];
                *target = blend(*target, pack(r, g, b), a);
            }
        }
    }
}

fn contrasting_ink(rgb: u32) -> u32 {
    fn linear(channel: u8) -> f32 {
        let unit = f32::from(channel) / 255.0;
        if unit <= 0.04045 {
            unit / 12.92
        } else {
            ((unit + 0.055) / 1.055).powf(2.4)
        }
    }
    let (red, green, blue) = channels(rgb);
    let luminance = 0.2126 * linear(red) + 0.7152 * linear(green) + 0.0722 * linear(blue);
    if luminance > 0.179 {
        0x000000
    } else {
        0xffffff
    }
}

fn unit_position(value: f32) -> f64 {
    if value.is_finite() {
        f64::from(value.clamp(0.0, 1.0))
    } else {
        0.5
    }
}

fn channels(rgb: u32) -> (u8, u8, u8) {
    ((rgb >> 16) as u8, (rgb >> 8) as u8, rgb as u8)
}

fn pack(r: u8, g: u8, b: u8) -> u32 {
    (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)
}

fn blend(base: u32, layer: u32, alpha: u8) -> u32 {
    let (r, g, b) = channels(base);
    let (lr, lg, lb) = channels(layer);
    let alpha = u32::from(alpha);
    let channel = |a, b| ((u32::from(a) * (255 - alpha) + u32::from(b) * alpha + 127) / 255) as u8;
    pack(channel(r, lr), channel(g, lg), channel(b, lb))
}

#[cfg(test)]
mod viewport_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use gibson::ui::native::NativeFrameId;
    use gibson::ui::{prelude::*, skins, UiEnvironment, UiRuntime};
    use std::sync::Arc;
    use std::time::Duration;

    fn instrument(key: &str, flipped: bool) -> Element<u8> {
        let mut source = RgbaRaster::new(3, 2);
        source.set(0, 0, [10, 30, 220, 255]);
        source.set(1, 0, [210, 160, 10, 255]);
        source.set(2, 1, [22, 200, 110, 255]);
        let plate = pixel_image(Arc::new(source), (3, 2));
        let control = button("Toggle vector field").key(key).on_press(7);
        let pane = panel("Instrument Δ");
        let pane = if flipped {
            pane.child(control).child(plate)
        } else {
            pane.child(plate).child(control)
        };
        screen().child(pane)
    }

    #[test]
    fn offscreen_pixels_and_actions_follow_tree_geometry_instead_of_key_names() {
        let mut rasterizer = SoftwareRenderer::default();
        let mut runtime = UiRuntime::new(skins::BLACK_ICE);
        let mut draw = |key: &str, order: bool, revision| {
            let tree = instrument(key, order);
            let scene = runtime
                .native_frame(
                    &tree,
                    UiEnvironment::default(),
                    Duration::ZERO,
                    NativeFrameId { view: 1, revision },
                )
                .unwrap();
            let mut pixels = vec![0; 420 * 180];
            let map = rasterizer
                .render(
                    Framebuffer {
                        pixels: &mut pixels,
                        width: 420,
                        height: 180,
                        scale: 1.0,
                    },
                    &scene,
                    None,
                    Palette::default(),
                )
                .unwrap();
            assert!(
                pixels.contains(&0x0a1edc)
                    && pixels.contains(&0xd2a00a)
                    && pixels.contains(&0x16c86e)
            );
            let point = (0..180)
                .flat_map(|y| (0..420).map(move |x| (x, y)))
                .find(|&(x, y)| map.target_at(x, y) == Some(&Key::named(key)))
                .unwrap();
            assert_eq!(runtime.activate_native(&map, point.0, point.1).actions, [7]);
            (pixels, point)
        };
        let (original, original_control) = draw("spore/ζ", false, 1);
        let (renamed, renamed_control) = draw("field-y[2]", false, 2);
        let (reordered, reordered_control) = draw("field-y[2]", true, 3);
        assert_eq!(original, renamed);
        assert_eq!(original_control, renamed_control);
        assert_ne!(original, reordered);
        assert_ne!(original_control, reordered_control);
    }

    #[test]
    fn control_appearance_changes_paint_without_changing_actions() {
        let mut renderer = SoftwareRenderer::default();
        let mut runtime = UiRuntime::new(skins::BLACK_ICE);
        let palette = Palette::default();
        for (revision, (appearance, fill)) in [
            (ControlAppearance::Standard, palette.surface),
            (ControlAppearance::Quiet, palette.background),
            (ControlAppearance::Primary, palette.accent),
        ]
        .into_iter()
        .enumerate()
        {
            let tree = screen().child(
                button("Select")
                    .key("option")
                    .control_appearance(appearance)
                    .on_press(7),
            );
            let scene = runtime
                .native_frame(
                    &tree,
                    UiEnvironment::default(),
                    Duration::ZERO,
                    NativeFrameId {
                        view: 1,
                        revision: revision as u64 + 1,
                    },
                )
                .unwrap();
            let mut pixels = vec![0; 240 * 120];
            let map = renderer
                .render(
                    Framebuffer {
                        pixels: &mut pixels,
                        width: 240,
                        height: 120,
                        scale: 1.0,
                    },
                    &scene,
                    None,
                    palette,
                )
                .unwrap();
            let point = (0..120)
                .flat_map(|y| (0..240).map(move |x| (x, y)))
                .filter(|&(x, y)| map.target_at(x, y) == Some(&Key::named("option")))
                .nth(240 * 4 + 4)
                .unwrap();
            assert_eq!(pixels[(point.1 * 240 + point.0) as usize], fill);
            assert_eq!(runtime.activate_native(&map, point.0, point.1).actions, [7]);
        }
        assert_eq!(contrasting_ink(0xffe4c1), 0x000000);
        assert_eq!(contrasting_ink(0x251836), 0xffffff);
    }

    #[test]
    fn rejects_out_of_budget_framebuffers_and_invalid_dpi() {
        assert!(validate_dimensions(12000, 12000, 1.0).is_err());
        assert!(validate_dimensions(100, 100, f64::NAN).is_err());
        assert!(validate_dimensions(100, 0, 1.0).is_err());
        assert!(validate_dimensions(100, 100, 2.0).is_ok());
    }
}

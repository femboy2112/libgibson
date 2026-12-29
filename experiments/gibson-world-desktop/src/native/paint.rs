use cosmic_text::{Attrs, Buffer, Color, Family, FontSystem, Metrics, Shaping, SwashCache, Weight};
use gibson::raster::{downscale_area, RgbRaster, RgbaRaster};
use gibson::ui::native::{
    composite_source, FramebufferRect, LogicalRect, NativeKind, NativeNode, NativeScene,
    PaintedTarget,
};
use gibson::ui::Key;

pub struct Typography {
    fonts: FontSystem,
    glyphs: SwashCache,
}

impl Typography {
    pub fn new() -> Self {
        Self {
            fonts: FontSystem::new(),
            glyphs: SwashCache::new(),
        }
    }
}

pub struct Canvas<'a> {
    pixels: &'a mut [u32],
    width: u32,
    height: u32,
    scale: f64,
    typography: &'a mut Typography,
}

type Color32 = u32;
const BACKGROUND: Color32 = 0x15121d;
const PANEL: Color32 = 0x201b2b;
const EDGE: Color32 = 0x443757;
const SELECTED: Color32 = 0x473464;
const ACCENT: Color32 = 0xc3a2ff;
const FOREGROUND: Color32 = 0xf2eafa;
const SUBDUED: Color32 = 0xbeb2ce;
const WARM: Color32 = 0xf3cf8f;

impl<'a> Canvas<'a> {
    pub fn new(
        pixels: &'a mut [u32],
        width: u32,
        height: u32,
        scale: f64,
        typography: &'a mut Typography,
    ) -> Self {
        Self {
            pixels,
            width,
            height,
            scale,
            typography,
        }
    }

    fn fill(&mut self, bounds: LogicalRect, color: Color32) {
        let (x0, y0, x1, y1) = self.physical(bounds);
        for y in y0..y1 {
            let row = (y * self.width) as usize;
            self.pixels[row + x0 as usize..row + x1 as usize].fill(color);
        }
    }

    fn physical(&self, bounds: LogicalRect) -> (u32, u32, u32, u32) {
        let scale = |value: i32, limit| ((f64::from(value) * self.scale).round() as u32).min(limit);
        (
            scale(bounds.x, self.width),
            scale(bounds.y, self.height),
            scale(bounds.x + bounds.width as i32, self.width),
            scale(bounds.y + bounds.height as i32, self.height),
        )
    }

    fn text(&mut self, bounds: LogicalRect, text: &str, size: f32, strong: bool, color: Color32) {
        let (x0, y0, x1, y1) = self.physical(bounds);
        if x0 == x1 || y0 == y1 || text.is_empty() {
            return;
        }
        let size = size * self.scale as f32;
        let metrics = Metrics::new(size, size * 1.30);
        let fonts = &mut self.typography.fonts;
        let mut layout = Buffer::new(fonts, metrics);
        layout.set_size(fonts, Some((x1 - x0) as f32), Some((y1 - y0) as f32));
        let attrs = Attrs::new().family(Family::SansSerif).weight(if strong {
            Weight::SEMIBOLD
        } else {
            Weight::NORMAL
        });
        layout.set_text(fonts, text, &attrs, Shaping::Advanced);
        let rgb = unpack(color);
        layout.draw(
            fonts,
            &mut self.typography.glyphs,
            Color::rgb(rgb.0, rgb.1, rgb.2),
            |x, y, w, h, color| {
                for row in y..y + h as i32 {
                    for column in x..x + w as i32 {
                        let (px, py) = (
                            i64::from(x0) + i64::from(column),
                            i64::from(y0) + i64::from(row),
                        );
                        if (i64::from(x0)..i64::from(x1)).contains(&px)
                            && (i64::from(y0)..i64::from(y1)).contains(&py)
                        {
                            let pixel =
                                &mut self.pixels[py as usize * self.width as usize + px as usize];
                            let (r, g, b) = unpack(*pixel);
                            let alpha = u32::from(color.a());
                            let blend = |base, layer| {
                                ((u32::from(base) * (255 - alpha) + u32::from(layer) * alpha + 127)
                                    / 255) as u8
                            };
                            *pixel = pack(
                                blend(r, color.r()),
                                blend(g, color.g()),
                                blend(b, color.b()),
                            );
                        }
                    }
                }
            },
        );
    }

    fn image(&mut self, bounds: LogicalRect, source: &RgbaRaster) {
        let (left, top, right, bottom) = self.physical(bounds);
        let fit = (f64::from(right - left) / f64::from(source.width()))
            .min(f64::from(bottom - top) / f64::from(source.height()))
            .min(1.0);
        let width = (f64::from(source.width()) * fit).floor() as u16;
        let height = (f64::from(source.height()) * fit).floor() as u16;
        if width == 0 || height == 0 {
            return;
        }
        let resized;
        let pixels = if width == source.width() && height == source.height() {
            source
        } else {
            resized = downscale_area(source, width, height);
            &resized
        };
        let mut plate = RgbRaster::new(width, height);
        plate.pixels_mut().fill(unpack(PANEL));
        composite_source(
            &mut plate,
            pixels,
            (0, 0),
            FramebufferRect {
                x: 0,
                y: 0,
                width: width.into(),
                height: height.into(),
            },
        );
        let x = left + (right - left - u32::from(width)) / 2;
        let y = top + (bottom - top - u32::from(height)) / 2;
        for (row, colors) in plate.pixels().chunks_exact(usize::from(width)).enumerate() {
            let start = (y as usize + row) * self.width as usize + x as usize;
            for (output, &(r, g, b)) in self.pixels[start..start + colors.len()]
                .iter_mut()
                .zip(colors)
            {
                *output = pack(r, g, b);
            }
        }
    }
}

fn rect(x: i32, y: i32, width: u32, height: u32) -> LogicalRect {
    LogicalRect {
        x,
        y,
        width,
        height,
    }
}

fn inset(bounds: LogicalRect, x: u32, y: u32) -> LogicalRect {
    rect(
        bounds.x + x as i32,
        bounds.y + y as i32,
        bounds.width.saturating_sub(x * 2),
        bounds.height.saturating_sub(y * 2),
    )
}

fn unpack(color: Color32) -> (u8, u8, u8) {
    ((color >> 16) as u8, (color >> 8) as u8, color as u8)
}

fn pack(r: u8, g: u8, b: u8) -> Color32 {
    (u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b)
}

fn find<'scene, 'source>(
    node: &'scene NativeNode<'source>,
    name: &str,
) -> Option<&'scene NativeNode<'source>> {
    if matches!(&node.key, Some(Key::Named(key)) if key == name) {
        return Some(node);
    }
    node.children
        .iter()
        .chain(&node.overlays)
        .find_map(|child| find(child, name))
}

struct Layout<'a, 'b, 'scene, 'source> {
    canvas: &'a mut Canvas<'b>,
    root: &'scene NativeNode<'source>,
    clip: LogicalRect,
    focus: Option<&'scene Key>,
    contrast: bool,
    targets: Vec<PaintedTarget>,
}

impl Layout<'_, '_, '_, '_> {
    fn label(&mut self, name: &str, bounds: LogicalRect, size: f32, strong: bool, color: Color32) {
        let Some(node) = find(self.root, name) else {
            return;
        };
        let text = match node.kind {
            NativeKind::Heading(text)
            | NativeKind::Text(text)
            | NativeKind::Status(text)
            | NativeKind::Modal(text) => text,
            _ => return,
        };
        self.canvas.text(bounds, text, size, strong, color);
    }

    fn control(&mut self, name: &str, bounds: LogicalRect, size: f32) {
        let Some(node) = find(self.root, name) else {
            return;
        };
        let Some(key) = &node.key else {
            return;
        };
        let focused = self.focus == Some(key);
        let (label, is_input) = match node.kind {
            NativeKind::Button(label) => (label, false),
            NativeKind::Input(input, placeholder) => (
                if input.text.is_empty() {
                    placeholder.unwrap_or("Write a message…")
                } else {
                    &input.text
                },
                true,
            ),
            _ => return,
        };
        let edge = if focused {
            WARM
        } else if self.contrast {
            ACCENT
        } else {
            EDGE
        };
        self.canvas.fill(bounds, edge);
        let body = if node.selected {
            SELECTED
        } else if is_input {
            BACKGROUND
        } else {
            PANEL
        };
        self.canvas.fill(
            inset(
                bounds,
                if focused { 2 } else { 1 },
                if focused { 2 } else { 1 },
            ),
            body,
        );
        let color = if node.disabled { SUBDUED } else { FOREGROUND };
        let text_bounds = inset(bounds, 10, if bounds.height < 34 { 4 } else { 8 });
        self.canvas.text(text_bounds, label, size, !is_input, color);
        if node.is_target {
            self.targets.push(PaintedTarget {
                key: key.clone(),
                bounds,
                clip: self.clip,
            });
        }
    }
}

pub fn paint(
    canvas: &mut Canvas<'_>,
    scene: &NativeScene<'_>,
    width: u32,
    height: u32,
    focus: Option<&Key>,
    contrast: bool,
) -> Vec<PaintedTarget> {
    let viewport = rect(0, 0, width, height);
    let mut layout = Layout {
        canvas,
        root: &scene.root,
        clip: viewport,
        focus,
        contrast,
        targets: Vec::new(),
    };
    layout.canvas.fill(viewport, BACKGROUND);
    let compact = width < 760 || height < 430;
    let pad = if compact { 14 } else { 38 };
    let title_y = if compact { 88 } else { 145 };
    let nav_y = if compact { 43 } else { 78 };
    let footer_y = height.saturating_sub(if compact { 22 } else { 38 }) as i32;
    let pad_i = pad as i32;
    let text_width = (if compact { width } else { width * 2 / 3 }).saturating_sub(2 * pad);
    layout.label(
        "brand",
        rect(
            pad_i,
            if compact { 8 } else { 20 },
            width.saturating_sub(pad * 2),
            44,
        ),
        if compact { 24.0 } else { 35.0 },
        true,
        FOREGROUND,
    );
    for (index, (name, button_width)) in [
        ("conversation", 74),
        ("inspection", 78),
        ("settings", 86),
        ("exit", 62),
    ]
    .into_iter()
    .enumerate()
    {
        layout.control(
            name,
            rect(
                pad_i + index as i32 * 89,
                nav_y,
                button_width,
                if compact { 31 } else { 38 },
            ),
            15.0,
        );
    }
    let rule_y = if compact { 81 } else { 128 };
    layout
        .canvas
        .fill(rect(pad_i, rule_y, width.saturating_sub(pad * 2), 1), EDGE);
    layout.label(
        "title",
        rect(pad_i, title_y, text_width, 37),
        if compact { 20.0 } else { 28.0 },
        true,
        ACCENT,
    );
    let has_draft = find(layout.root, "draft").is_some();
    let main_y = title_y + if compact { 30 } else { 64 };
    let detail_y = main_y + if compact { 21 } else { 70 };
    layout.label(
        "primary",
        rect(pad_i, main_y, text_width, if compact { 22 } else { 70 }),
        if compact { 16.0 } else { 22.0 },
        false,
        FOREGROUND,
    );
    layout.label(
        "secondary",
        rect(pad_i, detail_y, text_width, if compact { 19 } else { 59 }),
        if compact { 12.0 } else { 17.0 },
        false,
        SUBDUED,
    );
    let action_y = if compact {
        footer_y - 33
    } else if has_draft {
        footer_y - 71
    } else {
        detail_y + 63
    };
    let action_height = if compact { 28 } else { 43 };
    layout.control(
        "draft",
        rect(
            pad_i,
            action_y,
            text_width.saturating_sub(90),
            action_height,
        ),
        if compact { 13.0 } else { 17.0 },
    );
    layout.control(
        "send",
        rect(
            pad_i + text_width.saturating_sub(79) as i32,
            action_y,
            79,
            action_height,
        ),
        15.0,
    );
    layout.control("review", rect(pad_i, action_y, 102, action_height), 15.0);
    layout.control("contrast", rect(pad_i, action_y, 152, action_height), 15.0);
    if let Some(NativeKind::Image(source, _)) = find(layout.root, "art").map(|node| node.kind) {
        let x = width * 2 / 3 + pad / 2;
        let bounds = rect(
            x as i32,
            title_y + 14,
            width.saturating_sub(x + pad),
            height.saturating_sub(title_y as u32 + 96),
        );
        layout.canvas.fill(bounds, PANEL);
        layout.canvas.image(inset(bounds, 8, 8), source);
    }
    if find(layout.root, "decision").is_some() {
        let dialog_width = width.saturating_sub(44).min(485);
        let bounds = rect(
            ((width - dialog_width) / 2) as i32,
            (height / 2) as i32 - 65,
            dialog_width,
            153,
        );
        layout.canvas.fill(
            rect(
                0,
                rule_y + 1,
                width,
                height.saturating_sub(rule_y as u32 + 25),
            ),
            BACKGROUND,
        );
        layout.canvas.fill(bounds, ACCENT);
        layout.canvas.fill(inset(bounds, 2, 2), PANEL);
        let x = bounds.x + 18;
        layout.label(
            "decision",
            rect(x, bounds.y + 14, bounds.width - 36, 33),
            23.0,
            true,
            FOREGROUND,
        );
        layout.label(
            "decision-text",
            rect(x, bounds.y + 56, bounds.width - 36, 48),
            16.0,
            false,
            SUBDUED,
        );
        layout.control("decline", rect(x, bounds.y + 103, 97, 36), 15.0);
        layout.control("dismiss", rect(x + 108, bounds.y + 103, 72, 36), 15.0);
    }
    layout.label(
        "status",
        rect(pad_i, footer_y, width.saturating_sub(pad * 2), 23),
        13.0,
        false,
        SUBDUED,
    );
    layout.targets
}

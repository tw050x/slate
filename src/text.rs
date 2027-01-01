//! Font loading, cell metrics and glyph rasterisation.

use cosmic_text::{
    Attrs, Buffer, Family, FontSystem, Metrics, Shaping, Style, SwashCache, SwashContent, Weight,
};

use crate::theme;

/// What a cell shows: a character, any combining characters, and its style.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Cluster {
    pub c: char,
    pub combining: Vec<char>,
    pub bold: bool,
    pub italic: bool,
    pub wide: bool,
    pub small: bool,
}

pub struct Bitmap {
    /// Offset from the top left of the cell.
    pub x: i32,
    pub y: i32,
    pub width: u32,
    pub height: u32,
    /// RGBA. Ordinary glyphs are white with coverage in alpha.
    pub pixels: Vec<u8>,
    pub is_color: bool,
}

pub struct Text {
    system: FontSystem,
    swash: SwashCache,
    metrics: Metrics,
    small_metrics: Metrics,
    pub cell_width: f32,
    pub small_width: f32,
    pub cell_height: f32,
    baseline: f32,
}

impl Text {
    pub fn new(scale: f32) -> Self {
        let mut text = Text {
            system: FontSystem::new(),
            swash: SwashCache::new(),
            metrics: Metrics::new(1.0, 1.0),
            small_metrics: Metrics::new(1.0, 1.0),
            cell_width: 1.0,
            small_width: 1.0,
            cell_height: 1.0,
            baseline: 0.0,
        };
        text.set_scale(scale);
        text
    }

    pub fn set_scale(&mut self, scale: f32) {
        let size = self.whole_pixel_size(theme::FONT_SIZE * scale);
        let (advance, ascent, descent) = self.measure(Metrics::new(size, size));
        self.cell_width = advance.round();
        self.cell_height = (ascent + descent).ceil();
        self.baseline = ascent.round();
        self.metrics = Metrics::new(size, self.cell_height);

        // Small text shares the baseline of normal text.
        let size = self.whole_pixel_size(theme::SMALL_FONT_SIZE * scale);
        self.small_width = self.measure(Metrics::new(size, size)).0.round();
        self.small_metrics = Metrics::new(size, self.cell_height);
    }

    /// Nudge a font size so the advance is a whole number of pixels. Box-drawing characters
    /// then join up without gaps.
    fn whole_pixel_size(&mut self, nominal: f32) -> f32 {
        let (advance, _, _) = self.measure(Metrics::new(nominal, nominal));
        nominal * advance.round() / advance
    }

    /// Advance, ascent and descent of the font.
    fn measure(&mut self, metrics: Metrics) -> (f32, f32, f32) {
        let buffer = shape(&mut self.system, metrics, theme::FONT, "M", false, false);
        let line = &buffer.lines[0].layout_opt().expect("line was just shaped")[0];
        (line.w, line.max_ascent, line.max_descent)
    }

    pub fn rasterise(&mut self, cluster: &Cluster) -> Vec<Bitmap> {
        let bitmaps = self.rasterise_with(theme::FONT, cluster);
        // Single-width symbols are text, not emoji, unless the program asked for emoji with a
        // variation selector.
        let wants_emoji = cluster.wide || cluster.combining.contains(&'\u{fe0f}');
        if !wants_emoji && bitmaps.iter().any(|b| b.is_color) {
            for font in theme::SYMBOL_FONTS {
                let plain = self.rasterise_with(font, cluster);
                if !plain.is_empty() && plain.iter().all(|b| !b.is_color) {
                    return plain;
                }
            }
        }
        bitmaps
    }

    fn rasterise_with(&mut self, font: &str, cluster: &Cluster) -> Vec<Bitmap> {
        let s: String = std::iter::once(cluster.c)
            .chain(cluster.combining.iter().copied())
            .collect();
        let buffer = shape(
            &mut self.system,
            if cluster.small {
                self.small_metrics
            } else {
                self.metrics
            },
            font,
            &s,
            cluster.bold,
            cluster.italic,
        );

        let mut bitmaps = Vec::new();
        for glyph in buffer.layout_runs().flat_map(|run| run.glyphs) {
            let physical = glyph.physical((0.0, 0.0), 1.0);
            let Some(image) = self
                .swash
                .get_image_uncached(&mut self.system, physical.cache_key)
            else {
                continue;
            };
            let (width, height) = (image.placement.width, image.placement.height);
            if width == 0 || height == 0 {
                continue;
            }
            let is_color = image.content == SwashContent::Color;
            let pixels = if is_color {
                image.data
            } else {
                image
                    .data
                    .iter()
                    .flat_map(|a| [255, 255, 255, *a])
                    .collect()
            };
            bitmaps.push(Bitmap {
                x: physical.x + image.placement.left,
                y: physical.y + self.baseline as i32 - image.placement.top,
                width,
                height,
                pixels,
                is_color,
            });
        }
        bitmaps
    }
}

fn shape(
    system: &mut FontSystem,
    metrics: Metrics,
    font: &str,
    s: &str,
    bold: bool,
    italic: bool,
) -> Buffer {
    let attrs = Attrs::new()
        .family(Family::Name(font))
        .weight(if bold { Weight::BOLD } else { Weight::NORMAL })
        .style(if italic { Style::Italic } else { Style::Normal });
    let mut buffer = Buffer::new_empty(metrics);
    buffer.set_size(None, None);
    buffer.set_text(s, &attrs, Shaping::Advanced, None);
    buffer.shape_until_scroll(system, false);
    buffer
}

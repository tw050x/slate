//! Draws panes with the GPU: every rectangle and glyph is one instanced quad.

use std::collections::HashMap;
use std::sync::Arc;

use alacritty_terminal::Term;
use alacritty_terminal::event::EventListener;
use alacritty_terminal::grid::Dimensions;
use alacritty_terminal::index::{Column, Line, Point};
use alacritty_terminal::term::cell::Flags;
use alacritty_terminal::vte::ansi::{Color, CursorShape, NamedColor, Rgb};
use bytemuck::{Pod, Zeroable};
use unicode_width::UnicodeWidthChar;
use winit::window::Window;

use crate::blocks::block;
use crate::layout::Rect;
use crate::text::{Cluster, Text};
use crate::theme;
use crate::view::{INDENT, View};

const ATLAS_SIZE: u32 = 2048;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Quad {
    pos: [f32; 2],
    size: [f32; 2],
    uv_pos: [f32; 2],
    uv_size: [f32; 2],
    color: [u8; 4],
    kind: u32,
}

const SOLID: u32 = 0;
const GLYPH: u32 = 1;
const EMOJI: u32 = 2;
const BORDER: u32 = 3;
const FADE: u32 = 4;

/// A glyph in the atlas, positioned relative to its cell.
#[derive(Clone, Copy)]
struct Sprite {
    offset: [f32; 2],
    size: [f32; 2],
    uv: [f32; 2],
    kind: u32,
}

struct AtlasFull;

/// Glyph cache backed by one texture, filled left to right in rows.
struct Atlas {
    texture: wgpu::Texture,
    sprites: HashMap<Cluster, Vec<Sprite>>,
    x: u32,
    y: u32,
    row_height: u32,
}

impl Atlas {
    fn clear(&mut self) {
        self.sprites.clear();
        (self.x, self.y, self.row_height) = (0, 0, 0);
    }

    fn get(
        &mut self,
        queue: &wgpu::Queue,
        text: &mut Text,
        cluster: Cluster,
    ) -> Result<&[Sprite], AtlasFull> {
        if !self.sprites.contains_key(&cluster) {
            let mut sprites = Vec::new();
            for bitmap in text.rasterise(&cluster) {
                let (w, h) = (bitmap.width, bitmap.height);
                if w >= ATLAS_SIZE || h >= ATLAS_SIZE {
                    continue;
                }
                let (x, y) = self.allocate(w, h)?;
                queue.write_texture(
                    wgpu::TexelCopyTextureInfo {
                        texture: &self.texture,
                        mip_level: 0,
                        origin: wgpu::Origin3d { x, y, z: 0 },
                        aspect: wgpu::TextureAspect::All,
                    },
                    &bitmap.pixels,
                    wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(w * 4),
                        rows_per_image: None,
                    },
                    wgpu::Extent3d {
                        width: w,
                        height: h,
                        depth_or_array_layers: 1,
                    },
                );
                sprites.push(Sprite {
                    offset: [bitmap.x as f32, bitmap.y as f32],
                    size: [w as f32, h as f32],
                    uv: [x as f32, y as f32],
                    kind: if bitmap.is_color { EMOJI } else { GLYPH },
                });
            }
            self.sprites.insert(cluster.clone(), sprites);
        }
        Ok(&self.sprites[&cluster])
    }

    fn allocate(&mut self, w: u32, h: u32) -> Result<(u32, u32), AtlasFull> {
        // One spare pixel stops neighbours bleeding into scaled emoji.
        if self.x + w + 1 > ATLAS_SIZE {
            self.x = 0;
            self.y += self.row_height;
            self.row_height = 0;
        }
        if self.y + h + 1 > ATLAS_SIZE {
            return Err(AtlasFull);
        }
        let position = (self.x, self.y);
        self.x += w + 1;
        self.row_height = self.row_height.max(h + 1);
        Ok(position)
    }
}

/// A pane to draw: its terminal, where its text starts, and whether it has focus.
pub struct PaneView<'a, T> {
    pub term: &'a Term<T>,
    pub origin: [f32; 2],
    pub focused: bool,
    pub view: &'a View,
    /// Extra space above the input field's rows.
    pub field_gap: f32,
    /// How far to move the other rows down.
    pub output_shift: f32,
}

pub struct Renderer {
    surface: wgpu::Surface<'static>,
    device: wgpu::Device,
    queue: wgpu::Queue,
    config: wgpu::SurfaceConfiguration,
    pipeline: wgpu::RenderPipeline,
    bind_group: wgpu::BindGroup,
    viewport: wgpu::Buffer,
    instances: wgpu::Buffer,
    quads: Vec<Quad>,
    atlas: Atlas,
    pub text: Text,
}

impl Renderer {
    pub fn new(window: Arc<Window>) -> Result<Self, Box<dyn std::error::Error>> {
        let size = window.inner_size();
        let text = Text::new(window.scale_factor() as f32);

        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = instance.create_surface(window)?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        }))?;
        let (device, queue) =
            pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor::default()))?;

        let mut config = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .ok_or("the GPU cannot draw to this window")?;
        // Not an sRGB format: blending in gamma space is what makes terminal text look right.
        config.format = wgpu::TextureFormat::Bgra8Unorm;
        surface.configure(&device, &config);

        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("glyph atlas"),
            size: wgpu::Extent3d {
                width: ATLAS_SIZE,
                height: ATLAS_SIZE,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let viewport = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("viewport"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let shader = device.create_shader_module(wgpu::include_wgsl!("shader.wgsl"));
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("quads"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: None,
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: size_of::<Quad>() as u64,
                    step_mode: wgpu::VertexStepMode::Instance,
                    attributes: &wgpu::vertex_attr_array![
                        0 => Float32x2, 1 => Float32x2, 2 => Float32x2, 3 => Float32x2,
                        4 => Unorm8x4, 5 => Uint32
                    ],
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                ..Default::default()
            },
            depth_stencil: None,
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: None,
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format: config.format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: viewport.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(
                        &texture.create_view(&Default::default()),
                    ),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&sampler),
                },
            ],
        });
        let instances = instance_buffer(&device, 16 * 1024);

        Ok(Renderer {
            surface,
            device,
            queue,
            config,
            pipeline,
            bind_group,
            viewport,
            instances,
            quads: Vec::new(),
            atlas: Atlas {
                texture,
                sprites: HashMap::new(),
                x: 0,
                y: 0,
                row_height: 0,
            },
            text,
        })
    }

    pub fn resize(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 {
            (self.config.width, self.config.height) = (width, height);
            self.surface.configure(&self.device, &self.config);
        }
    }

    pub fn set_scale(&mut self, scale: f32) {
        self.text.set_scale(scale);
        self.atlas.clear();
    }

    pub fn begin(&mut self) {
        self.quads.clear();
    }

    /// Fade everything drawn so far in a pane that isn't the focused one.
    pub fn fade(&mut self, rect: Rect) {
        let mut quad = solid([rect.x, rect.y], [rect.w, rect.h], theme::BACKGROUND);
        quad.color[3] = (theme::INACTIVE_FADE * 255.0) as u8;
        self.quads.push(quad);
    }

    /// The line between two panes, fading in over `fade` pixels from its top.
    pub fn divider(&mut self, rect: Rect, fade: f32) {
        self.quads.push(Quad {
            uv_pos: [fade, 0.0],
            kind: if fade > 0.0 { FADE } else { SOLID },
            ..solid([rect.x, rect.y], [rect.w, rect.h], theme::DIVIDER_COLOR)
        });
    }

    /// The card behind a submitted command.
    pub fn card(&mut self, rect: Rect, radius: f32, color: Rgb) {
        // A border thick enough to leave no hole.
        self.rounded(rect, radius, rect.w.max(rect.h), color);
    }

    pub fn fill(&mut self, rect: Rect, color: Rgb) {
        self.quads
            .push(solid([rect.x, rect.y], [rect.w, rect.h], color));
    }

    /// A see-through light layer, or only its border.
    pub fn veil(&mut self, rect: Rect, radius: f32, border: Option<f32>, strength: f32) {
        let border = border.unwrap_or(rect.w.max(rect.h));
        self.rounded(rect, radius, border, theme::FOREGROUND);
        if let Some(quad) = self.quads.last_mut() {
            quad.color[3] = (strength * 255.0).round() as u8;
        }
    }

    /// A see-through light rectangle.
    pub fn tint(&mut self, rect: Rect, strength: f32) {
        let mut quad = solid([rect.x, rect.y], [rect.w, rect.h], theme::FOREGROUND);
        quad.color[3] = (strength * 255.0).round() as u8;
        self.quads.push(quad);
    }

    fn rounded(&mut self, rect: Rect, radius: f32, border: f32, color: Rgb) {
        self.quads.push(Quad {
            uv_pos: [radius, border],
            kind: BORDER,
            ..solid([rect.x, rect.y], [rect.w, rect.h], color)
        });
    }

    pub fn pane<T: EventListener>(&mut self, view: &PaneView<T>) {
        let start = self.quads.len();
        if self.try_pane(view).is_err() {
            // The atlas filled up. Quads already queued for other panes point at glyphs that
            // are about to move, so they may be wrong for this one frame.
            self.quads.truncate(start);
            self.atlas.clear();
            let _ = self.try_pane(view);
        }
    }

    fn try_pane<T: EventListener>(&mut self, view: &PaneView<T>) -> Result<(), AtlasFull> {
        let content = view.term.renderable_content();
        let (cw, ch) = (self.text.cell_width, self.text.cell_height);
        let line_width = (ch / 16.0).round().max(1.0);
        let cursor = content.cursor;
        let cursor_shape = match cursor.shape {
            CursorShape::Block if !view.focused => CursorShape::HollowBlock,
            shape => shape,
        };
        let cursor_color = theme::palette(NamedColor::Cursor as usize, content.colors);
        let background = theme::palette(NamedColor::Background as usize, content.colors);

        // Glyphs may overhang their cell, so they all go on top of every background.
        let mut glyphs = Vec::new();
        let grid = view.term.grid();
        let field_row = view.view.field_row().unwrap_or(usize::MAX);
        let cells = view.view.rows().flat_map(|(i, row)| {
            (0..grid.columns())
                .map(move |column| (i, row, Point::new(Line(row.line), Column(column))))
        });
        for (i, row, point) in cells {
            let cell = &grid[point];
            let cw = if row.small { self.text.small_width } else { cw };
            let flags = cell.flags;
            if flags.intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER) {
                continue;
            }
            let width = if flags.contains(Flags::WIDE_CHAR) {
                cw * 2.0
            } else {
                cw
            };
            let gap = if i >= field_row {
                view.field_gap
            } else {
                view.output_shift
            };
            let pos = [
                view.origin[0] + (point.column.0 + if row.indent { INDENT } else { 0 }) as f32 * cw,
                view.origin[1] + i as f32 * ch + gap,
            ];

            let mut fg = theme::resolve(cell.fg, content.colors);
            let mut bg = theme::resolve(cell.bg, content.colors);
            let mut has_bg = cell.bg != Color::Named(NamedColor::Background);
            if flags.contains(Flags::DIM) {
                fg = theme::dim(fg);
            }
            if flags.contains(Flags::INVERSE) {
                (fg, bg, has_bg) = (bg, fg, true);
            }
            if content.selection.is_some_and(|s| s.contains(point)) {
                (bg, has_bg) = (theme::SELECTION, true);
                if flags.contains(Flags::INVERSE) {
                    fg = theme::FOREGROUND;
                }
            }
            let under_cursor = point == cursor.point;
            if under_cursor && cursor_shape == CursorShape::Block {
                (fg, bg, has_bg) = (background, cursor_color, true);
            }
            if has_bg {
                self.rect(pos, [width, ch], bg);
            }
            if under_cursor {
                let t = line_width;
                let [x, y] = pos;
                match cursor_shape {
                    CursorShape::Beam => self.rect(pos, [t, ch], cursor_color),
                    CursorShape::Underline => self.rect([x, y + ch - t], [width, t], cursor_color),
                    CursorShape::HollowBlock => {
                        self.rect(pos, [width, t], cursor_color);
                        self.rect([x, y + ch - t], [width, t], cursor_color);
                        self.rect(pos, [t, ch], cursor_color);
                        self.rect([x + width - t, y], [t, ch], cursor_color);
                    }
                    CursorShape::Block | CursorShape::Hidden => {}
                }
            }

            if flags.contains(Flags::HIDDEN) {
                continue;
            }
            if flags.intersects(Flags::ALL_UNDERLINES) {
                let color = cell
                    .underline_color()
                    .map_or(fg, |c| theme::resolve(c, content.colors));
                let y = pos[1] + ch - line_width * 2.0;
                self.rect([pos[0], y], [width, line_width], color);
                if flags.contains(Flags::DOUBLE_UNDERLINE) {
                    let y = y - line_width * 2.0;
                    self.rect([pos[0], y], [width, line_width], color);
                }
            }
            if flags.contains(Flags::STRIKEOUT) {
                let y = pos[1] + (ch * 0.55).round();
                self.rect([pos[0], y], [width, line_width], fg);
            }

            let combining = cell.zerowidth().unwrap_or_default();
            if (cell.c == ' ' || cell.c == '\t') && combining.is_empty() {
                continue;
            }
            if let Some((parts, opacity)) = block(cell.c) {
                let color = [fg.r, fg.g, fg.b, (opacity * 255.0) as u8];
                for [left, top, right, bottom] in parts {
                    let [x0, x1] = [left, right].map(|v| (v * cw).round());
                    let [y0, y1] = [top, bottom].map(|v| (v * ch).round());
                    self.quads.push(Quad {
                        color,
                        ..solid([pos[0] + x0, pos[1] + y0], [x1 - x0, y1 - y0], fg)
                    });
                }
                continue;
            }
            let cluster = Cluster {
                c: cell.c,
                combining: combining.to_vec(),
                bold: flags.contains(Flags::BOLD),
                italic: flags.contains(Flags::ITALIC),
                wide: flags.contains(Flags::WIDE_CHAR),
                small: row.small,
            };
            self.glyphs(cluster, pos, fg, &mut glyphs)?;
        }
        self.quads.append(&mut glyphs);
        Ok(())
    }

    /// Queue the glyphs for one cell.
    fn glyphs(
        &mut self,
        cluster: Cluster,
        pos: [f32; 2],
        color: Rgb,
        out: &mut Vec<Quad>,
    ) -> Result<(), AtlasFull> {
        let (cw, ch) = (self.text.cell_width, self.text.cell_height);
        let width = if cluster.wide { cw * 2.0 } else { cw };
        for s in self.atlas.get(&self.queue, &mut self.text, cluster)? {
            let (mut offset, mut size) = (s.offset, s.size);
            if s.kind == EMOJI {
                // Fit emoji to the space the grid gives them.
                let scale = (width / size[0]).min(ch / size[1]).min(1.0);
                size = size.map(|v| v * scale);
                offset = [(width - size[0]) / 2.0, (ch - size[1]) / 2.0];
            }
            out.push(Quad {
                pos: [pos[0] + offset[0], pos[1] + offset[1]],
                size,
                uv_pos: s.uv,
                uv_size: s.size,
                color: [color.r, color.g, color.b, 255],
                kind: s.kind,
            });
        }
        Ok(())
    }

    /// Draw a line of plain text with its top left at `pos`.
    pub fn label(&mut self, text: &str, pos: [f32; 2], color: Rgb, strength: f32) {
        self.faded_line(text, pos, color, strength, false);
    }

    /// Like `label`, in small text on the same baseline.
    pub fn small_label(&mut self, text: &str, pos: [f32; 2], color: Rgb, strength: f32) {
        self.faded_line(text, pos, color, strength, true);
    }

    fn faded_line(&mut self, text: &str, pos: [f32; 2], color: Rgb, strength: f32, small: bool) {
        let start = self.quads.len();
        self.text_line(text, pos, color, small);
        for quad in &mut self.quads[start..] {
            quad.color[3] = (strength * 255.0).round() as u8;
        }
    }

    fn text_line(&mut self, text: &str, mut pos: [f32; 2], color: Rgb, small: bool) {
        let width = if small {
            self.text.small_width
        } else {
            self.text.cell_width
        };
        let mut quads = Vec::new();
        let mut chars = text.chars().peekable();
        while let Some(c) = chars.next() {
            // Accents in macOS file names are usually separate characters.
            let combining = std::iter::from_fn(|| chars.next_if(|c| c.width() == Some(0)));
            let cluster = Cluster {
                c,
                combining: combining.collect(),
                bold: false,
                italic: false,
                wide: c.width() == Some(2),
                small,
            };
            let columns = if cluster.wide { 2.0 } else { 1.0 };
            if c != ' ' && self.glyphs(cluster, pos, color, &mut quads).is_err() {
                // Only when the atlas is full. Drawing a pane clears it, so skip this frame.
                return;
            }
            pos[0] += columns * width;
        }
        self.quads.append(&mut quads);
    }

    fn rect(&mut self, pos: [f32; 2], size: [f32; 2], c: Rgb) {
        self.quads.push(solid(pos, size, c));
    }

    /// Draw everything queued since `begin`. Returns false if the frame should be retried.
    pub fn present(&mut self) -> bool {
        use wgpu::CurrentSurfaceTexture::*;
        let frame = match self.surface.get_current_texture() {
            Success(frame) | Suboptimal(frame) => frame,
            Outdated | Lost => {
                self.surface.configure(&self.device, &self.config);
                return false;
            }
            Timeout => return false,
            // Nothing is visible. Winit tells us when that changes.
            Occluded | Validation => return true,
        };

        if self.quads.len() > self.instances.size() as usize / size_of::<Quad>() {
            self.instances = instance_buffer(&self.device, self.quads.len().next_power_of_two());
        }
        let atlas = ATLAS_SIZE as f32;
        let viewport = [
            self.config.width as f32,
            self.config.height as f32,
            atlas,
            atlas,
        ];
        self.queue
            .write_buffer(&self.viewport, 0, bytemuck::cast_slice(&viewport));
        self.queue
            .write_buffer(&self.instances, 0, bytemuck::cast_slice(&self.quads));

        let bg = theme::BACKGROUND;
        let channel = |v: u8| v as f64 / 255.0;
        let view = frame.texture.create_view(&Default::default());
        let mut encoder = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: channel(bg.r),
                            g: channel(bg.g),
                            b: channel(bg.b),
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&self.pipeline);
            pass.set_bind_group(0, &self.bind_group, &[]);
            pass.set_vertex_buffer(0, self.instances.slice(..));
            pass.draw(0..4, 0..self.quads.len() as u32);
        }
        self.queue.submit([encoder.finish()]);
        self.queue.present(frame);
        true
    }
}

fn solid(pos: [f32; 2], size: [f32; 2], c: Rgb) -> Quad {
    Quad {
        pos,
        size,
        uv_pos: [0.0; 2],
        uv_size: [0.0; 2],
        color: [c.r, c.g, c.b, 255],
        kind: SOLID,
    }
}

fn instance_buffer(device: &wgpu::Device, quads: usize) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("quads"),
        size: (quads * size_of::<Quad>()) as u64,
        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    })
}

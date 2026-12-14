//! One-off live viewer AI upscale (`Action::Upscale`): enlarges or repairs the currently open
//! image once on demand with an installed Local AI upscale model, showing the result live over
//! the viewer with Model switcher, Before / After toggle, draggable Split comparison, and
//! Save copy…. Never runs automatically while browsing; closes and frees its texture and buffer
//! on Done, Escape, or leaving the image.

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use crossbeam_channel::{Receiver, Sender};
use specular_convert::{Format, Options, encode};
use specular_core::{CancelToken, Orientation};
use specular_decode::{DecodeRequest, Session as DecodeSession};
use specular_gfx::winit::event_loop::ActiveEventLoop;
use specular_gfx::{Align, DrawList, Gpu, Icon, Rect, TexId, Text, TextStyle, UiRenderer, wgpu};
use specular_i18n::{I18n, t};
use specular_input::{Action, Group, Key, KeyCombo, NamedKey};
use specular_theme::{Palette, metrics};
use specular_widgets::{PaletteItem, accesskit};

use super::ai::upscale::{self as ai_upscale, UpscaleOutput};
use super::markup::{Button, bar};
use super::{App, items};
use crate::loader::ImageId;

const A11Y_BASE: u64 = 0x7700_0000_0000_0000;
/// Logical-px half-width of the grab zone around the split divider line.
const SPLIT_GRAB: f32 = 14.0;

/// What a click or screen reader hits on the upscale bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hit {
    Model,
    Before,
    Split,
    Save,
    Stop,
    Retry,
    Done,
}

/// Snapshot of the upscale overlay for drawing and accessibility.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct UpscaleView {
    pub model_name: String,
    pub model_count: usize,
    pub running: bool,
    pub ready: bool,
    pub saving: bool,
    pub failed: bool,
    pub before: bool,
    pub split: bool,
    pub split_at: f32,
    pub status: String,
    pub focus: Option<usize>,
}

impl UpscaleView {
    pub fn focusables(&self) -> Vec<Hit> {
        let mut v = Vec::new();
        if self.model_count > 1 {
            v.push(Hit::Model);
        }
        if self.running {
            v.push(Hit::Stop);
        } else if self.ready {
            v.extend([Hit::Before, Hit::Split, Hit::Save, Hit::Done]);
        } else {
            if self.failed {
                v.push(Hit::Retry);
            }
            v.push(Hit::Done);
        }
        v
    }

    pub fn enabled(&self, h: Hit) -> bool {
        match h {
            Hit::Model => !self.saving && self.model_count > 1,
            Hit::Before | Hit::Split => self.ready && !self.running,
            Hit::Save => self.ready && !self.running && !self.saving,
            Hit::Stop => self.running,
            Hit::Retry => self.failed && !self.running,
            Hit::Done => true,
        }
    }

    pub fn label(&self, h: Hit) -> String {
        match h {
            Hit::Model => self.model_name.clone(),
            Hit::Before => t!("upscale-before-after"),
            Hit::Split => t!("upscale-split"),
            Hit::Save => t!("upscale-save"),
            Hit::Stop => t!("upscale-stop"),
            Hit::Retry => t!("upscale-retry"),
            Hit::Done => t!("upscale-done"),
        }
    }
}

/// Geometry recorded while drawing, for hit testing and AccessKit bounds.
#[derive(Clone, Debug, Default)]
pub(super) struct Drawn {
    pub bar: Rect,
    pub hits: Vec<(Rect, Hit)>,
    /// The draggable split divider `(x, clip_rect)` in logical px while Split is active.
    pub split_line: Option<(f32, Rect)>,
}

/// The divider's x coordinate for fraction `at` from the reading direction's start.
fn split_x(at: f32, bounds: Rect, rtl: bool) -> f32 {
    let f = at.clamp(0.02, 0.98);
    if rtl {
        bounds.right() - bounds.w * f
    } else {
        bounds.x + bounds.w * f
    }
}

/// The fraction from the reading direction's start when dragged to `x`.
fn split_fraction(x: f32, bounds: Rect, rtl: bool) -> f32 {
    let f = (x - bounds.x) / bounds.w.max(1.0);
    let f = if rtl { 1.0 - f } else { f };
    f.clamp(0.02, 0.98)
}

/// A small translucent pill label over the picture (matching Develop's Before/After chips).
fn chip(
    dl: &mut DrawList,
    text: &mut Text,
    pal: &Palette,
    s: &str,
    at: (f32, f32),
    ts: f32,
    end: bool,
) -> Rect {
    let style = TextStyle::new(metrics::FONT_SMALL * ts).weight(600.0);
    let b = text.layout(s, style, None, Align::Start);
    let g = ts.max(1.0);
    let w = b.width + 16.0 * g;
    let h = b.height + 8.0 * g;
    let x = if end { at.0 - w } else { at.0 };
    let r = Rect::new(x, at.1, w, h);
    dl.rect(r, metrics::RADIUS_SM, pal.glass);
    dl.stroke_rect(r, metrics::RADIUS_SM, pal.glass_border, 1.0);
    text.draw(dl, &b, r.x + 8.0 * g, r.y + 4.0 * g, pal.text);
    r
}

/// Draws the live upscaled picture (with optional Split clipping and divider) and the floating
/// control bar.
#[allow(clippy::too_many_arguments)]
pub(super) fn draw(
    dl: &mut DrawList,
    text: &mut Text,
    pal: &Palette,
    v: &UpscaleView,
    tex: Option<TexId>,
    pic: Rect,
    area: Rect,
    rtl: bool,
    ts: f32,
) -> Drawn {
    let g = ts.max(1.0);
    let visible_pic = area.intersect(&pic);
    let split_bounds = if visible_pic.w > 1.0 && visible_pic.h > 1.0 {
        visible_pic
    } else {
        area
    };
    let show_upscaled = v.ready && !v.before && tex.is_some();
    let show_split = show_upscaled && v.split;
    let mid = split_x(v.split_at, split_bounds, rtl);

    if let Some(tex_id) = tex
        && show_upscaled
    {
        let clip = if show_split {
            let after_side = if rtl {
                Rect::new(area.x, area.y, (mid - area.x).max(0.0), area.h)
            } else {
                Rect::new(mid, area.y, (area.right() - mid).max(0.0), area.h)
            };
            after_side.intersect(&area)
        } else {
            area
        };
        if clip.w > 0.0 && clip.h > 0.0 {
            dl.push_clip(clip);
            dl.rect(pic, 0.0, pal.canvas);
            dl.image(pic, [0.0, 0.0, 1.0, 1.0], tex_id, 0.0);
            dl.pop_clip();
        }
    }

    let focus = v.focus.and_then(|i| v.focusables().get(i).copied());
    let hits = v.focusables();
    let buttons: Vec<Button> = hits
        .iter()
        .map(|h| Button {
            label: v.label(*h),
            enabled: v.enabled(*h),
            active: (*h == Hit::Before && v.before)
                || (*h == Hit::Split && v.split && !v.before)
                || *h == Hit::Done,
            focused: focus == Some(*h),
        })
        .collect();
    let (bar_rect, rects, ..) = bar(
        dl,
        text,
        pal,
        &t!("upscale-title"),
        &buttons,
        None,
        &v.status,
        0.0,
        area,
        rtl,
        ts,
    );

    let chip_top = (bar_rect.bottom() + 8.0 * g).min(area.bottom() - 32.0 * g);
    let mut split_line = None;
    if show_split {
        dl.push_clip(area);
        dl.line((mid, area.y), (mid, area.bottom()), 2.0, pal.text);
        let grip = Rect::new(
            mid - 7.0 * g,
            area.center().1 - 18.0 * g,
            14.0 * g,
            36.0 * g,
        );
        dl.rect_border(grip, 7.0 * g, pal.surface_raised, pal.text, 1.5);
        for dy in [-6.0, 0.0, 6.0] {
            let y = area.center().1 + dy * g;
            dl.line((mid - 3.0 * g, y), (mid + 3.0 * g, y), 1.0, pal.text_muted);
        }
        let (bx, ax) = if rtl {
            (mid + 8.0 * g, mid - 8.0 * g)
        } else {
            (mid - 8.0 * g, mid + 8.0 * g)
        };
        chip(dl, text, pal, &t!("upscale-original"), (bx, chip_top), ts, !rtl);
        chip(dl, text, pal, &t!("upscale-upscaled"), (ax, chip_top), ts, rtl);
        dl.pop_clip();
        split_line = Some((mid, split_bounds));
    } else if v.ready && v.before {
        let start_x = if rtl {
            area.right() - 12.0 * g
        } else {
            area.x + 12.0 * g
        };
        dl.push_clip(area);
        chip(
            dl,
            text,
            pal,
            &t!("upscale-original"),
            (start_x, chip_top),
            ts,
            rtl,
        );
        dl.pop_clip();
    }

    Drawn {
        bar: bar_rect,
        hits: rects.into_iter().zip(hits).collect(),
        split_line,
    }
}

fn bounds(r: Rect, scale: f64) -> accesskit::Rect {
    accesskit::Rect {
        x0: f64::from(r.x) * scale,
        y0: f64::from(r.y) * scale,
        x1: f64::from(r.x + r.w) * scale,
        y1: f64::from(r.y + r.h) * scale,
    }
}

fn node(h: Hit) -> u64 {
    match h {
        Hit::Model => 1,
        Hit::Before => 2,
        Hit::Split => 3,
        Hit::Save => 4,
        Hit::Stop => 5,
        Hit::Retry => 6,
        Hit::Done => 7,
    }
}

pub(super) fn target(id: u64, v: &UpscaleView) -> Option<Hit> {
    let k = id.checked_sub(A11Y_BASE)?;
    v.focusables().into_iter().find(|h| node(*h) == k)
}

/// AccessKit toolbar nodes for the floating upscale bar.
pub(super) fn a11y(tree: &mut accesskit::TreeUpdate, v: &UpscaleView, d: &Drawn, scale: f64) {
    use accesskit::{Node, NodeId, Role, Toggled};
    let mut bar_n = Node::new(Role::Toolbar);
    bar_n.set_label(t!("upscale-title"));
    bar_n.set_description(v.status.clone());
    bar_n.set_bounds(bounds(d.bar, scale));
    let focusables = v.focusables();
    let focus_hit = v.focus.and_then(|i| focusables.get(i).copied());
    let mut ids = Vec::new();
    let mut nodes = Vec::new();
    let mut focus_id = None;
    for h in &focusables {
        let id = NodeId(A11Y_BASE + node(*h));
        let mut n = Node::new(Role::Button);
        match h {
            Hit::Before => n.set_toggled(if v.before { Toggled::True } else { Toggled::False }),
            Hit::Split => n.set_toggled(if v.split && !v.before {
                Toggled::True
            } else {
                Toggled::False
            }),
            _ => {}
        }
        n.set_label(v.label(*h));
        if let Some((r, _)) = d.hits.iter().find(|(_, x)| x == h) {
            n.set_bounds(bounds(*r, scale));
        }
        if v.enabled(*h) {
            n.add_action(accesskit::Action::Click);
        } else {
            n.set_disabled();
        }
        n.add_action(accesskit::Action::Focus);
        if focus_hit == Some(*h) {
            focus_id = Some(id);
        }
        ids.push(id);
        nodes.push((id, n));
    }
    bar_n.set_children(ids);
    if let Some((_, root)) = tree.nodes.iter_mut().find(|(id, _)| *id == NodeId(1)) {
        root.push_child(NodeId(A11Y_BASE));
    }
    tree.nodes.push((NodeId(A11Y_BASE), bar_n));
    tree.nodes.extend(nodes);
    if let Some(id) = focus_id {
        tree.focus = id;
    }
}

// ---------------------------------------------------------------------------------------------
// State & image helpers.

/// Cached decoded, upright source RGBA8 so switching installed models skips re-decoding.
struct SourceRgba {
    w: u32,
    h: u32,
    rgba: Vec<u8>,
}

/// Completed full-resolution upscaled image kept in RAM for live preview and Save copy….
struct UpscaledImage {
    src_w: u32,
    src_h: u32,
    w: u32,
    h: u32,
    rgba: Arc<Vec<u8>>,
    model_name: String,
    on_gpu: bool,
    elapsed: Duration,
}

/// An in-flight upscale job on `"ai-upscale-view"`.
struct Running {
    job_id: u64,
    cancel: CancelToken,
    progress: Arc<(AtomicUsize, AtomicUsize)>,
    shown_progress: (usize, usize),
}

/// Active viewer upscale session.
pub(super) struct Session {
    image_id: ImageId,
    path: PathBuf,
    orient: Orientation,
    decode_session: Arc<dyn DecodeSession>,
    source: Option<Arc<SourceRgba>>,
    /// Installed `(manifest_id, display_name)` pairs.
    models: Vec<(String, String)>,
    model_idx: usize,
    running: Option<Running>,
    result: Option<UpscaledImage>,
    needs_upload: bool,
    error: Option<String>,
    before: bool,
    split: bool,
    split_at: f32,
    split_drag: bool,
    saving: bool,
    focus: Option<usize>,
    drawn: Drawn,
}

enum Done {
    Upscaled {
        job_id: u64,
        source: Option<Arc<SourceRgba>>,
        result: Result<Option<UpscaleOutput>, String>,
    },
    Saved(Result<PathBuf, String>),
    SaveCancelled,
}

struct Tex {
    _tex: wgpu::Texture,
    id: TexId,
}

pub(super) struct UpscaleState {
    pub open: Option<Session>,
    tex: Option<Tex>,
    retired: Vec<TexId>,
    tx: Sender<Done>,
    rx: Receiver<Done>,
    next_job: u64,
}

impl Default for UpscaleState {
    fn default() -> Self {
        let (tx, rx) = crossbeam_channel::unbounded();
        UpscaleState {
            open: None,
            tex: None,
            retired: Vec::new(),
            tx,
            rx,
            next_job: 0,
        }
    }
}

impl std::fmt::Debug for UpscaleState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UpscaleState")
            .field("open", &self.open.is_some())
            .finish_non_exhaustive()
    }
}

impl UpscaleState {
    /// Drops the old GPU texture after a device reset and queues re-upload from RAM.
    pub(super) fn gpu_reset(&mut self) {
        self.tex = None;
        self.retired.clear();
        if let Some(o) = self.open.as_mut() {
            o.needs_upload = o.result.is_some();
        }
    }

    /// Uploads a newly finished upscaled picture and releases any retired textures.
    pub(super) fn upload(&mut self, gpu: &Gpu, ui: &mut UiRenderer) {
        for id in self.retired.drain(..) {
            ui.unregister_texture(id);
        }
        let Some(o) = self.open.as_mut() else {
            if let Some(t) = self.tex.take() {
                ui.unregister_texture(t.id);
            }
            return;
        };
        if !o.needs_upload {
            return;
        }
        let Some(res) = o.result.as_ref() else {
            o.needs_upload = false;
            return;
        };
        let max_dim = gpu.device.limits().max_texture_dimension_2d.max(1);
        let (tw, th, pixels) = fit_texture_limit(&res.rgba, res.w, res.h, max_dim);
        let (tex, id) = upload_rgba(gpu, ui, tw, th, &pixels);
        if let Some(old) = self.tex.replace(Tex { _tex: tex, id }) {
            ui.unregister_texture(old.id);
        }
        o.needs_upload = false;
    }

    pub(super) fn texture(&self) -> Option<TexId> {
        self.tex.as_ref().map(|t| t.id)
    }

    pub(super) fn set_drawn(&mut self, d: Drawn) {
        if let Some(o) = self.open.as_mut() {
            o.drawn = d;
        }
    }

    pub(super) fn a11y(&self, tree: &mut accesskit::TreeUpdate, v: &UpscaleView, scale: f64) {
        if let Some(o) = &self.open {
            a11y(tree, v, &o.drawn, scale);
        }
    }
}

fn upload_rgba(gpu: &Gpu, ui: &mut UiRenderer, w: u32, h: u32, rgba: &[u8]) -> (wgpu::Texture, TexId) {
    let size = wgpu::Extent3d {
        width: w,
        height: h,
        depth_or_array_layers: 1,
    };
    let tex = gpu.device.create_texture(&wgpu::TextureDescriptor {
        label: Some("ai upscale preview"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    gpu.queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &tex,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4 * w),
            rows_per_image: None,
        },
        size,
    );
    let view = tex.create_view(&Default::default());
    let id = ui.register_texture(gpu, &view);
    (tex, id)
}

/// Ensures an RGBA8 buffer fits within the GPU's `max_texture_dimension_2d`, downscaling only
/// for display while leaving the full-resolution buffer untouched for saving.
fn fit_texture_limit(rgba: &[u8], w: u32, h: u32, max_dim: u32) -> (u32, u32, Cow<'_, [u8]>) {
    if w <= max_dim && h <= max_dim {
        return (w, h, Cow::Borrowed(rgba));
    }
    let scale = f64::from(max_dim) / f64::from(w.max(h).max(1));
    let tw = ((f64::from(w) * scale).floor() as u32).clamp(1, max_dim);
    let th = ((f64::from(h) * scale).floor() as u32).clamp(1, max_dim);
    let mut out = vec![0u8; tw as usize * th as usize * 4];
    let sw = w as usize;
    let sh = h as usize;
    let rx = sw as f64 / tw as f64;
    let ry = sh as f64 / th as f64;
    for y in 0..th as usize {
        let sy = ((y as f64 + 0.5) * ry - 0.5).clamp(0.0, (sh - 1) as f64);
        let y0 = sy.floor() as usize;
        let y1 = (y0 + 1).min(sh - 1);
        let fy = sy - y0 as f64;
        for x in 0..tw as usize {
            let sx = ((x as f64 + 0.5) * rx - 0.5).clamp(0.0, (sw - 1) as f64);
            let x0 = sx.floor() as usize;
            let x1 = (x0 + 1).min(sw - 1);
            let fx = sx - x0 as f64;
            let i00 = (y0 * sw + x0) * 4;
            let i10 = (y0 * sw + x1) * 4;
            let i01 = (y1 * sw + x0) * 4;
            let i11 = (y1 * sw + x1) * 4;
            let di = (y * tw as usize + x) * 4;
            for c in 0..4 {
                let top = f64::from(rgba[i00 + c]) * (1.0 - fx) + f64::from(rgba[i10 + c]) * fx;
                let bot = f64::from(rgba[i01 + c]) * (1.0 - fx) + f64::from(rgba[i11 + c]) * fx;
                let v = top * (1.0 - fy) + bot * fy;
                out[di + c] = v.round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    (tw, th, Cow::Owned(out))
}

/// Default filename offered in Save copy… (`photo.jpg` → `photo-upscaled.png`).
fn default_save_name(path: &Path) -> String {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("image");
    format!("{stem}-upscaled.png")
}

/// Sibling `.part` path written first and atomically renamed into `out`.
fn part_path(out: &Path) -> PathBuf {
    let mut name = out.as_os_str().to_os_string();
    name.push(".part");
    PathBuf::from(name)
}

/// Output format chosen from a user's save-dialog file extension (defaulting to PNG).
fn format_for_path(path: &Path) -> Format {
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        Some("jpg" | "jpeg") => Format::Jpeg,
        Some("webp") => Format::Webp,
        Some("tif" | "tiff") => Format::Tiff,
        Some("jxl") => Format::Jxl,
        Some("avif") => Format::Avif,
        _ => Format::Png,
    }
}

/// Encodes straight RGBA8 pixels into the chosen output format.
fn encode_rgba(rgba: &[u8], w: u32, h: u32, format: Format) -> Result<Vec<u8>, String> {
    let n = w as usize * h as usize;
    if rgba.len() < n * 4 {
        return Err("upscaled pixel buffer truncated".into());
    }
    let slice = &rgba[..n * 4];
    let opaque = slice.chunks_exact(4).all(|p| p[3] == 255);
    let (channels, samples) = if !format.alpha() {
        let mut rgb = Vec::with_capacity(n * 3);
        for p in slice.chunks_exact(4) {
            let a = u16::from(p[3]);
            if a == 255 {
                rgb.extend_from_slice(&p[..3]);
            } else {
                let inv = 255 - a;
                rgb.push(((u16::from(p[0]) * a + 255 * inv + 127) / 255) as u8);
                rgb.push(((u16::from(p[1]) * a + 255 * inv + 127) / 255) as u8);
                rgb.push(((u16::from(p[2]) * a + 255 * inv + 127) / 255) as u8);
            }
        }
        (3, specular_convert::pixels::Samples::Eight(rgb))
    } else if opaque {
        let mut rgb = Vec::with_capacity(n * 3);
        for p in slice.chunks_exact(4) {
            rgb.extend_from_slice(&p[..3]);
        }
        (3, specular_convert::pixels::Samples::Eight(rgb))
    } else {
        (4, specular_convert::pixels::Samples::Eight(slice.to_vec()))
    };
    let px = specular_convert::pixels::Pixels {
        width: w,
        height: h,
        channels,
        samples,
    };
    let opts = Options {
        format,
        jpeg_quality: 92,
        png_effort: 6,
        webp_quality: None,
        tiff_deflate: true,
        ..Options::default()
    };
    encode::encode(&opts, &px, &encode::Meta::default())
}

// ---------------------------------------------------------------------------------------------
// App integration.

impl App {
    /// `Action::Upscale`: toggles the live one-off viewer upscale on the current image, or offers
    /// a direct jump to Settings › Local AI when no upscale model is installed yet.
    pub(super) fn upscale_open(&mut self) {
        if self.upscale.open.is_some() {
            self.upscale_close();
            return;
        }
        let Some(id) = self.current_id() else { return };
        let Some(img) = self.images.get(&id) else {
            return;
        };
        let Some(decode_session) = img.session.clone() else {
            return;
        };
        let path = img.path.clone();
        let orient = img.orient.unwrap_or(Orientation::NORMAL);

        let models = ai_upscale::model_options();
        if models.is_empty() {
            let now = self.now();
            self.chrome.open_list(
                t!("upscale-title"),
                vec![PaletteItem {
                    id: items::UPSCALE_SETTINGS,
                    label: t!("upscale-open-settings"),
                    key: None,
                    unavailable: None,
                    icon: Icon::Settings,
                }],
                None,
            );
            self.chrome.toast(t!("upscale-needs-model"), None, now);
            self.redraw = true;
            return;
        }

        // Keep viewer tools mutually exclusive.
        self.sheets_close();
        self.upscale.open = Some(Session {
            image_id: id,
            path,
            orient,
            decode_session,
            source: None,
            models,
            model_idx: 0,
            running: None,
            result: None,
            needs_upload: false,
            error: None,
            before: false,
            split: false,
            split_at: 0.5,
            split_drag: false,
            saving: false,
            focus: None,
            drawn: Drawn::default(),
        });
        self.upscale_start();
    }

    /// Handles the missing-model palette entry ("Open Local AI settings…").
    pub(super) fn upscale_item(&mut self, id: u64) -> bool {
        if id != items::UPSCALE_SETTINGS {
            return false;
        }
        self.chrome.close_modal();
        self.chrome.open_settings_at("ai.upscale");
        self.redraw = true;
        true
    }

    /// Closes the live upscale preview, cancelling any active run and freeing GPU & RAM buffers.
    pub(super) fn upscale_close(&mut self) {
        if let Some(o) = self.upscale.open.take()
            && let Some(run) = o.running
        {
            run.cancel.cancel();
        }
        if let Some(t) = self.upscale.tex.take() {
            self.upscale.retired.push(t.id);
        }
        self.redraw = true;
    }

    /// Starts (or restarts) upscaling the open image with the currently selected model.
    fn upscale_start(&mut self) {
        let Some(o) = self.upscale.open.as_mut() else {
            return;
        };
        if let Some(prev) = o.running.take() {
            prev.cancel.cancel();
        }
        o.error = None;
        self.upscale.next_job += 1;
        let job_id = self.upscale.next_job;
        let cancel = CancelToken::new();
        let progress = Arc::new((AtomicUsize::new(0), AtomicUsize::new(0)));
        o.running = Some(Running {
            job_id,
            cancel: cancel.clone(),
            progress: progress.clone(),
            shown_progress: (0, 0),
        });

        let model_id = o
            .models
            .get(o.model_idx)
            .map(|(id, _)| id.clone())
            .unwrap_or_default();
        let decode_session = o.decode_session.clone();
        let cached_source = o.source.clone();
        let orient = o.orient;
        let tx = self.upscale.tx.clone();
        let gpu = self
            .gfx
            .as_ref()
            .map(|g| (g.gpu.device.clone(), g.gpu.queue.clone()));
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get().min(8));

        self.loader.background("ai-upscale-view", move |l| {
            let wake = l.waker();
            let (source, result) = match cached_source {
                Some(src) => {
                    let r = ai_upscale::upscale_once(
                        Some(&model_id),
                        gpu,
                        threads,
                        &src.rgba,
                        src.w,
                        src.h,
                        &cancel,
                        |done, total| {
                            progress.0.store(done, Ordering::Relaxed);
                            progress.1.store(total, Ordering::Relaxed);
                            wake();
                        },
                    );
                    (Some(src), r)
                }
                None => match decode_session
                    .decode(&DecodeRequest::full(1), &cancel)
                    .map_err(|e| crate::error_text::reason(&e))
                {
                    Ok(_) if cancel.is_cancelled() => (None, Ok(None)),
                    Ok(raster) => {
                        let (w, h, rgba) = crate::clipboard::oriented_rgba(&raster, orient);
                        let src = Arc::new(SourceRgba {
                            w: w as u32,
                            h: h as u32,
                            rgba,
                        });
                        let r = ai_upscale::upscale_once(
                            Some(&model_id),
                            gpu,
                            threads,
                            &src.rgba,
                            src.w,
                            src.h,
                            &cancel,
                            |done, total| {
                                progress.0.store(done, Ordering::Relaxed);
                                progress.1.store(total, Ordering::Relaxed);
                                wake();
                            },
                        );
                        (Some(src), r)
                    }
                    Err(e) => (None, Err(e)),
                },
            };
            let _ = tx.send(Done::Upscaled {
                job_id,
                source,
                result,
            });
            wake();
        });
        self.redraw = true;
    }

    /// Saves the full-resolution upscaled copy via a native save dialog on a background thread.
    fn upscale_save(&mut self) {
        let Some(o) = self.upscale.open.as_mut() else {
            return;
        };
        if o.saving {
            return;
        }
        let Some(res) = o.result.as_ref() else {
            return;
        };
        o.saving = true;
        let rgba = res.rgba.clone();
        let (w, h) = (res.w, res.h);
        let name = default_save_name(&o.path);
        let dir = o.path.parent().map(Path::to_path_buf);
        let title = t!("upscale-save-title");
        let tx = self.upscale.tx.clone();
        self.loader.background("dlg-upscale-save", move |l| {
            let mut d = rfd::FileDialog::new()
                .set_title(&title)
                .add_filter("PNG", &["png"])
                .add_filter("JPEG", &["jpg", "jpeg"])
                .add_filter("WebP", &["webp"])
                .add_filter("TIFF", &["tif", "tiff"])
                .set_file_name(&name);
            if let Some(dir) = dir {
                d = d.set_directory(dir);
            }
            let Some(out) = d.save_file() else {
                let _ = tx.send(Done::SaveCancelled);
                l.waker()();
                return;
            };
            let fmt = format_for_path(&out);
            let r = encode_rgba(&rgba, w, h, fmt).and_then(|bytes| {
                let tmp = part_path(&out);
                std::fs::write(&tmp, &bytes)
                    .and_then(|()| std::fs::rename(&tmp, &out))
                    .map_err(|e| {
                        let _ = std::fs::remove_file(&tmp);
                        crate::error_text::io_reason(&e)
                    })
                    .map(|()| out)
            });
            let _ = tx.send(Done::Saved(r));
            l.waker()();
        });
        self.redraw = true;
    }

    /// Drains background upscale/save results, tracks tile progress, and auto-closes if the
    /// user navigated away or left the viewer.
    pub(super) fn upscale_tick(&mut self) {
        if let Some(o) = self.upscale.open.as_ref() {
            let cur_orient = self
                .current_id()
                .and_then(|id| self.images.get(&id))
                .and_then(|img| img.orient);
            let left_image = self.current_id() != Some(o.image_id)
                || cur_orient.is_some_and(|or| or != o.orient);
            if left_image
                || self.gallery_active()
                || self.develop_active()
                || self.mpr_active()
                || self.linked_active()
            {
                self.upscale_close();
            }
        }

        let mut toast: Option<String> = None;
        let mut announce: Option<String> = None;
        while let Ok(done) = self.upscale.rx.try_recv() {
            self.redraw = true;
            match done {
                Done::Upscaled {
                    job_id,
                    source,
                    result,
                } => {
                    let Some(o) = self.upscale.open.as_mut() else {
                        continue;
                    };
                    if let Some(src) = source
                        && o.source.is_none()
                    {
                        o.source = Some(src);
                    }
                    if o.running.as_ref().is_none_or(|r| r.job_id != job_id) {
                        continue;
                    }
                    o.running = None;
                    match result {
                        Ok(Some(out)) => {
                            let (src_w, src_h) = o
                                .source
                                .as_ref()
                                .map_or((out.width / out.scale.max(1), out.height / out.scale.max(1)), |s| (s.w, s.h));
                            o.result = Some(UpscaledImage {
                                src_w,
                                src_h,
                                w: out.width,
                                h: out.height,
                                rgba: Arc::new(out.rgba),
                                model_name: out.model_name,
                                on_gpu: out.on_gpu,
                                elapsed: out.elapsed,
                            });
                            o.needs_upload = true;
                            o.error = None;
                            o.before = false;
                            announce = self.upscale_view().map(|v| v.status);
                        }
                        Ok(None) => {
                            // Cancelled.
                        }
                        Err(e) => {
                            o.error = Some(e);
                            announce = self.upscale_view().map(|v| v.status);
                        }
                    }
                }
                Done::Saved(Ok(path)) => {
                    if let Some(o) = self.upscale.open.as_mut() {
                        o.saving = false;
                    }
                    let name = path
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    toast = Some(t!("upscale-saved", file = name));
                }
                Done::Saved(Err(reason)) => {
                    if let Some(o) = self.upscale.open.as_mut() {
                        o.saving = false;
                    }
                    toast = Some(t!("upscale-save-failed", reason = reason));
                }
                Done::SaveCancelled => {
                    if let Some(o) = self.upscale.open.as_mut() {
                        o.saving = false;
                    }
                }
            }
        }

        if let Some(o) = self.upscale.open.as_mut()
            && let Some(run) = o.running.as_mut()
        {
            let cur = (
                run.progress.0.load(Ordering::Relaxed),
                run.progress.1.load(Ordering::Relaxed),
            );
            if cur != run.shown_progress {
                run.shown_progress = cur;
                self.redraw = true;
            }
        }

        if let Some(msg) = toast {
            let now = self.now();
            self.chrome.toast(msg, None, now);
        }
        if let Some(msg) = announce {
            self.chrome.announce_status(msg);
        }
    }

    /// Snapshot of the upscale overlay for rendering and accessibility.
    pub(super) fn upscale_view(&self) -> Option<UpscaleView> {
        let o = self.upscale.open.as_ref()?;
        if self.current_id() != Some(o.image_id)
            || self.gallery_active()
            || self.develop_active()
            || self.mpr_active()
            || self.linked_active()
        {
            return None;
        }
        let loc = I18n::global().localizer();
        let active_name = o
            .models
            .get(o.model_idx)
            .map(|(_, name)| name.clone())
            .unwrap_or_default();
        let status = if o.saving {
            t!("upscale-saving")
        } else if let Some(run) = &o.running {
            let (done, total) = run.shown_progress;
            if total > 0 {
                t!(
                    "upscale-progress",
                    model = active_name.clone(),
                    done = loc.integer(done.min(total) as i64),
                    total = loc.integer(total as i64)
                )
            } else {
                t!("upscale-loading", model = active_name.clone())
            }
        } else if let Some(err) = &o.error {
            t!("upscale-failed", reason = err.clone())
        } else if let Some(res) = &o.result {
            let engine = if res.on_gpu {
                t!("paths-engine-gpu")
            } else {
                t!("paths-engine-cpu")
            };
            let seconds = specular_i18n::fixed(res.elapsed.as_secs_f64(), 1);
            if res.w != res.src_w || res.h != res.src_h {
                t!(
                    "upscale-ready-scaled",
                    model = res.model_name.clone(),
                    sw = loc.integer(i64::from(res.src_w)),
                    sh = loc.integer(i64::from(res.src_h)),
                    w = loc.integer(i64::from(res.w)),
                    h = loc.integer(i64::from(res.h)),
                    seconds = seconds,
                    engine = engine
                )
            } else {
                t!(
                    "upscale-ready-same",
                    model = res.model_name.clone(),
                    w = loc.integer(i64::from(res.w)),
                    h = loc.integer(i64::from(res.h)),
                    seconds = seconds,
                    engine = engine
                )
            }
        } else {
            String::new()
        };
        Some(UpscaleView {
            model_name: active_name,
            model_count: o.models.len(),
            running: o.running.is_some(),
            ready: o.result.is_some(),
            saving: o.saving,
            failed: o.error.is_some(),
            before: o.before,
            split: o.split,
            split_at: o.split_at,
            status,
            focus: o.focus,
        })
    }

    fn upscale_hit(&mut self, h: Hit) {
        match h {
            Hit::Model => {
                if let Some(o) = self.upscale.open.as_mut()
                    && o.models.len() > 1
                {
                    o.model_idx = (o.model_idx + 1) % o.models.len();
                    self.upscale_start();
                }
            }
            Hit::Before => {
                if let Some(o) = self.upscale.open.as_mut() {
                    o.before = !o.before;
                    let msg = if o.before {
                        t!("upscale-original")
                    } else {
                        t!("upscale-upscaled")
                    };
                    self.chrome.announce_status(msg);
                }
            }
            Hit::Split => {
                if let Some(o) = self.upscale.open.as_mut() {
                    if o.before {
                        o.before = false;
                        o.split = true;
                    } else {
                        o.split = !o.split;
                    }
                }
            }
            Hit::Save => self.upscale_save(),
            Hit::Stop => {
                let keep = self
                    .upscale
                    .open
                    .as_ref()
                    .is_some_and(|o| o.result.is_some());
                if keep {
                    if let Some(o) = self.upscale.open.as_mut()
                        && let Some(run) = o.running.take()
                    {
                        run.cancel.cancel();
                    }
                } else {
                    self.upscale_close();
                }
            }
            Hit::Retry => self.upscale_start(),
            Hit::Done => self.upscale_close(),
        }
        self.redraw = true;
    }

    pub(super) fn upscale_key(&mut self, combo: Option<&KeyCombo>, el: &ActiveEventLoop) -> bool {
        let Some(v) = self.upscale_view() else {
            return false;
        };
        let Some(combo) = combo else { return true };
        let focusables = v.focusables();
        let n = focusables.len();
        let focus = v.focus.and_then(|i| focusables.get(i).copied());
        let mods = combo.mods;
        let move_focus = |me: &mut App, d: i32| {
            if n == 0 {
                return;
            }
            if let Some(o) = me.upscale.open.as_mut() {
                let i = o.focus.map_or(if d > 0 { 0 } else { n - 1 }, |i| {
                    (i as i32 + d).rem_euclid(n as i32) as usize
                });
                o.focus = Some(i);
            }
            if let Some(v) = me.upscale_view()
                && let Some(h) = v.focus.and_then(|i| v.focusables().get(i).copied())
            {
                me.chrome.announce_status(v.label(h));
            }
        };
        let rtl = self.rtl();
        match combo.key {
            Key::Named(NamedKey::Escape) => {
                if self
                    .upscale
                    .open
                    .as_ref()
                    .is_some_and(|o| o.focus.is_some())
                {
                    if let Some(o) = self.upscale.open.as_mut() {
                        o.focus = None;
                    }
                } else {
                    self.upscale_close();
                }
            }
            Key::Named(NamedKey::Tab) if mods.shift => move_focus(self, -1),
            Key::Named(NamedKey::Tab) => move_focus(self, 1),
            Key::Named(NamedKey::Enter | NamedKey::Space) if focus.is_some() => {
                if let Some(h) = focus
                    && v.enabled(h)
                {
                    self.upscale_hit(h);
                }
            }
            Key::Char('\\') if !mods.ctrl && !mods.alt && !mods.meta && v.enabled(Hit::Before) => {
                self.upscale_hit(Hit::Before);
            }
            Key::Char('|') if !mods.ctrl && !mods.alt && !mods.meta && v.enabled(Hit::Split) => {
                self.upscale_hit(Hit::Split);
            }
            Key::Char('m' | 'M')
                if !mods.ctrl && !mods.alt && !mods.meta && v.enabled(Hit::Model) =>
            {
                self.upscale_hit(Hit::Model);
            }
            Key::Char('s' | 'S') if (mods.ctrl || mods.meta) && !mods.alt && v.enabled(Hit::Save) => {
                self.upscale_hit(Hit::Save);
            }
            Key::Named(NamedKey::ArrowLeft | NamedKey::ArrowRight)
                if v.split && !v.before && focus.is_none() =>
            {
                let right = combo.key == Key::Named(NamedKey::ArrowRight);
                let step = if mods.shift { 0.20 } else { 0.05 };
                let delta = if right != rtl { step } else { -step };
                if let Some(o) = self.upscale.open.as_mut() {
                    o.split_at = (o.split_at + delta).clamp(0.02, 0.98);
                }
            }
            _ => {
                if let Some(a) = self.keymap.lookup(combo)
                    && (a.group() == Group::ZoomPan
                        || a == Action::ToggleFullscreen
                        || a == Action::Upscale)
                {
                    if a == Action::Upscale {
                        self.upscale_close();
                    } else {
                        self.action(a, el);
                    }
                }
            }
        }
        self.redraw = true;
        true
    }

    /// Primary mouse button while upscaling/previewing; returns true when consumed.
    pub(super) fn upscale_button(&mut self, lp: (f32, f32), down: bool) -> bool {
        let Some(o) = self.upscale.open.as_mut() else {
            return false;
        };
        if !down {
            let was_drag = o.split_drag;
            o.split_drag = false;
            return was_drag || o.drawn.bar.contains(lp);
        }
        let hit = o
            .drawn
            .hits
            .iter()
            .find(|(r, _)| r.contains(lp))
            .map(|x| x.1);
        if let Some(h) = hit {
            if self.upscale_view().is_some_and(|v| v.enabled(h)) {
                self.upscale_hit(h);
            }
            return true;
        }
        if o.drawn.bar.contains(lp) {
            return true;
        }
        if let Some((x, bounds)) = o.drawn.split_line
            && (lp.0 - x).abs() <= SPLIT_GRAB * self.chrome.text_scale.max(1.0)
            && (bounds.y..=bounds.bottom()).contains(&lp.1)
        {
            o.split_drag = true;
            let rtl = self.rtl();
            if let Some(o) = self.upscale.open.as_mut() {
                o.split_at = split_fraction(lp.0, bounds, rtl);
            }
            self.redraw = true;
            return true;
        }
        false
    }

    /// Pointer motion while dragging the split divider.
    pub(super) fn upscale_motion(&mut self, p: (f32, f32)) -> bool {
        let drag = self
            .upscale
            .open
            .as_ref()
            .and_then(|o| o.split_drag.then_some(o.drawn.split_line).flatten());
        let Some((_, bounds)) = drag else {
            return false;
        };
        let lp = self.logical(p);
        let rtl = self.rtl();
        if let Some(o) = self.upscale.open.as_mut() {
            o.split_at = split_fraction(lp.0, bounds, rtl);
        }
        self.redraw = true;
        true
    }

    pub(super) fn upscale_a11y_request(&mut self, req: &accesskit::ActionRequest) -> bool {
        if self.upscale.open.is_none() || req.target_node.0 & !0xFFFF != A11Y_BASE {
            return false;
        }
        if let Some(v) = self.upscale_view()
            && let Some(h) = target(req.target_node.0, &v)
        {
            match req.action {
                accesskit::Action::Click if v.enabled(h) => self.upscale_hit(h),
                accesskit::Action::Focus => {
                    if let Some(i) = v.focusables().iter().position(|x| *x == h)
                        && let Some(o) = self.upscale.open.as_mut()
                    {
                        o.focus = Some(i);
                    }
                }
                _ => {}
            }
        }
        self.redraw = true;
        true
    }

    /// Recovers cleanly if a background upscale or save task panics.
    pub(super) fn upscale_lost(&mut self, task: &str) {
        let Some(o) = self.upscale.open.as_mut() else {
            return;
        };
        if task == "ai-upscale-view" {
            o.running = None;
            o.error = Some(t!("error-reason-internal"));
            self.redraw = true;
        } else if task == "dlg-upscale-save" {
            o.saving = false;
            self.redraw = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_view() -> UpscaleView {
        UpscaleView {
            model_name: "4× Nomos WebPhoto".into(),
            model_count: 2,
            running: false,
            ready: true,
            saving: false,
            failed: false,
            before: false,
            split: true,
            split_at: 0.5,
            status: "1,200 × 800 → 4,800 × 3,200 · 2.4 s (GPU)".into(),
            focus: None,
        }
    }

    #[test]
    fn focusables_reflect_state_and_model_count() {
        let mut v = sample_view();
        assert_eq!(
            v.focusables(),
            vec![Hit::Model, Hit::Before, Hit::Split, Hit::Save, Hit::Done]
        );
        v.model_count = 1;
        assert_eq!(
            v.focusables(),
            vec![Hit::Before, Hit::Split, Hit::Save, Hit::Done]
        );
        v.running = true;
        assert_eq!(v.focusables(), vec![Hit::Stop]);
        v.model_count = 2;
        assert_eq!(v.focusables(), vec![Hit::Model, Hit::Stop]);
        v.running = false;
        v.ready = false;
        v.failed = true;
        assert_eq!(v.focusables(), vec![Hit::Model, Hit::Retry, Hit::Done]);
    }

    #[test]
    fn split_clamps_and_mirrors_for_rtl() {
        let b = Rect::new(100.0, 0.0, 200.0, 100.0);
        assert!((split_x(0.5, b, false) - 200.0).abs() < 1e-4);
        assert!((split_x(0.25, b, false) - 150.0).abs() < 1e-4);
        assert!((split_x(0.25, b, true) - 250.0).abs() < 1e-4);
        assert!((split_fraction(50.0, b, false) - 0.02).abs() < 1e-4);
        assert!((split_fraction(500.0, b, false) - 0.98).abs() < 1e-4);
        assert!((split_fraction(250.0, b, true) - 0.25).abs() < 1e-4);
    }

    #[test]
    fn default_save_name_and_part_path_preserve_stem() {
        assert_eq!(
            default_save_name(Path::new("/photos/IMG_001.jpg")),
            "IMG_001-upscaled.png"
        );
        assert_eq!(
            default_save_name(Path::new("/photos/noext")),
            "noext-upscaled.png"
        );
        assert_eq!(
            part_path(Path::new("/photos/a.b-upscaled.png")),
            PathBuf::from("/photos/a.b-upscaled.png.part")
        );
    }

    #[test]
    fn format_detection_and_encode_round_trip() {
        assert_eq!(format_for_path(Path::new("a.png")), Format::Png);
        assert_eq!(format_for_path(Path::new("a.JPG")), Format::Jpeg);
        assert_eq!(format_for_path(Path::new("a.jpeg")), Format::Jpeg);
        assert_eq!(format_for_path(Path::new("a.webp")), Format::Webp);
        assert_eq!(format_for_path(Path::new("a.tif")), Format::Tiff);
        assert_eq!(format_for_path(Path::new("a.unknown")), Format::Png);

        let rgba = vec![
            255, 0, 0, 255, 0, 255, 0, 128, 0, 0, 255, 255, 255, 255, 255, 255,
        ];
        let png = encode_rgba(&rgba, 2, 2, Format::Png).unwrap();
        assert!(png.starts_with(b"\x89PNG"));
        let jpg = encode_rgba(&rgba, 2, 2, Format::Jpeg).unwrap();
        assert!(jpg.starts_with(&[0xFF, 0xD8, 0xFF]));
        let webp = encode_rgba(&rgba, 2, 2, Format::Webp).unwrap();
        assert!(webp.starts_with(b"RIFF"));
    }

    #[test]
    fn fit_texture_limit_borrows_within_limit_and_downscales_oversized() {
        let small = vec![100u8; 4 * 4 * 4];
        let (w, h, cow) = fit_texture_limit(&small, 4, 4, 8192);
        assert_eq!((w, h), (4, 4));
        assert!(matches!(cow, Cow::Borrowed(_)));

        let big = vec![200u8; 20 * 10 * 4];
        let (w, h, cow) = fit_texture_limit(&big, 20, 10, 8);
        assert_eq!((w, h), (8, 4));
        assert!(matches!(cow, Cow::Owned(_)));
        assert_eq!(cow.len(), 8 * 4 * 4);
        assert_eq!(cow[0], 200);
    }

    #[test]
    fn a11y_targets_every_focusable_control() {
        let v = sample_view();
        for h in v.focusables() {
            assert_eq!(target(A11Y_BASE + node(h), &v), Some(h));
        }
        assert_eq!(target(A11Y_BASE, &v), None);
    }

    #[test]
    fn draw_and_a11y_audit_are_clean_in_ltr_and_rtl() {
        let area = Rect::new(0.0, 0.0, 960.0, 640.0);
        let pic = Rect::new(80.0, 60.0, 800.0, 520.0);
        let pal = Palette::dark();
        let en = specular_i18n::langid!("en-US");
        let he = specular_i18n::langid!("he");
        for (name, lang, rtl) in [("ltr", &en, false), ("he-rtl", &he, true)] {
            specular_i18n::I18n::with_thread_language(lang.clone(), || {
                let mut dl = DrawList::new(1.0);
                let mut text = Text::new();
                let v = sample_view();
                let d = draw(&mut dl, &mut text, &pal, &v, Some(TexId(1)), pic, area, rtl, 1.0);
                assert_eq!(d.hits.len(), v.focusables().len());
                assert!(d.split_line.is_some());
                for (r, _) in &d.hits {
                    assert!(d.bar.contains((r.center().0, r.center().1)));
                }
                let mut tree = super::super::a11y_audit::window((area.w, area.h), 1.0);
                a11y(&mut tree, &v, &d, 1.0);
                super::super::a11y_audit::expect_clean(&format!("upscale-{name}"), &tree, rtl);
            });
        }
    }
}

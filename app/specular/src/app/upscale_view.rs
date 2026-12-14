//! One-off live viewer AI upscale (`Action::Upscale`): enlarges or repairs the currently open
//! image once on demand with an installed Local AI upscale model. Small images (`<= 16` tiles)
//! start immediately; larger photos open a scope bar offering a fast 2×2-tile **Preview centre**,
//! live **Upscale view** as you pan/zoom, or **Full image**. Shows steady-state tile ETA while
//! running, automatically turns on the draggable **Split** comparison and smoothly zooms onto
//! the upscaled detail on completion, supports **Before / After**, Model switching, and atomic
//! **Save copy…**, and closes/restores the prior view while freeing GPU & RAM buffers on Done,
//! Escape, or leaving the image. Never runs automatically while browsing.

use std::borrow::Cow;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use crossbeam_channel::{Receiver, Sender};
use specular_convert::{Format, Options, encode};
use specular_core::{CancelToken, Orientation};
use specular_decode::{DecodeRequest, Session as DecodeSession};
use specular_gfx::winit::event_loop::ActiveEventLoop;
use specular_gfx::{Align, DrawList, Gpu, Icon, Rect, TexId, Text, TextStyle, UiRenderer, wgpu};
use specular_i18n::{I18n, t};
use specular_input::{Action, Group, Key, KeyCombo, NamedKey};
use specular_render::ZoomMode;
use specular_theme::{Palette, metrics};
use specular_widgets::{PaletteItem, accesskit};

use super::ai::upscale::{self as ai_upscale, UpscaleOutput, UpscalePlan};
use super::markup::{Button, bar};
use super::{App, items};
use crate::loader::ImageId;

const A11Y_BASE: u64 = 0x7700_0000_0000_0000;
/// Logical-px half-width of the grab zone around the split divider line.
const SPLIT_GRAB: f32 = 14.0;
/// Images requiring more tiles than this open with a fast region-preview choice instead of
/// immediately launching a multi-second full-image run.
const AUTO_RUN_MAX_TILES: usize = 16;

/// Integer pixel rectangle inside the upright full-resolution source image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Region {
    pub x: u32,
    pub y: u32,
    pub w: u32,
    pub h: u32,
}

impl Region {
    fn full(w: u32, h: u32) -> Self {
        Self {
            x: 0,
            y: 0,
            w: w.max(1),
            h: h.max(1),
        }
    }

    fn is_full(self, fw: u32, fh: u32) -> bool {
        self.x == 0 && self.y == 0 && self.w == fw.max(1) && self.h == fh.max(1)
    }

    fn clamp_to(self, fw: u32, fh: u32) -> Self {
        let fw = fw.max(1);
        let fh = fh.max(1);
        let x = self.x.min(fw - 1);
        let y = self.y.min(fh - 1);
        let w = self.w.max(1).min(fw - x);
        let h = self.h.max(1).min(fh - y);
        Self { x, y, w, h }
    }

    fn normalized(self, fw: u32, fh: u32) -> [f32; 4] {
        let fw = fw.max(1) as f32;
        let fh = fh.max(1) as f32;
        [
            self.x as f32 / fw,
            self.y as f32 / fh,
            (self.x + self.w) as f32 / fw,
            (self.y + self.h) as f32 / fh,
        ]
    }
}

/// Candidate sub-region offered for fast preview on large images.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RegionChoice {
    region: Region,
    tiles: usize,
    /// `true` when matching the user's zoomed viewport; `false` for a centered preview patch.
    is_view: bool,
}

/// Picks either the user's zoomed viewport (when `< 85%` of the image area is visible and it
/// uses fewer tiles than the whole photo) or a fast centered `2×2`-tile preview patch.
fn choose_region(
    vis: (f32, f32, f32, f32),
    disp: (f32, f32),
    full_dims: (u32, u32),
    plan: &UpscalePlan,
) -> Option<RegionChoice> {
    let (fw, fh) = (full_dims.0.max(1), full_dims.1.max(1));
    let (dw, dh) = (disp.0.max(1.0), disp.1.max(1.0));
    let x0 = ((vis.0 / dw).clamp(0.0, 1.0) * fw as f32).floor() as u32;
    let y0 = ((vis.1 / dh).clamp(0.0, 1.0) * fh as f32).floor() as u32;
    let x1 = ((vis.2 / dw).clamp(0.0, 1.0) * fw as f32).ceil() as u32;
    let y1 = ((vis.3 / dh).clamp(0.0, 1.0) * fh as f32).ceil() as u32;
    let x0 = x0.min(fw - 1);
    let y0 = y0.min(fh - 1);
    let vw = x1.saturating_sub(x0).max(1).min(fw - x0);
    let vh = y1.saturating_sub(y0).max(1).min(fh - y0);
    let vis_region = Region {
        x: x0,
        y: y0,
        w: vw,
        h: vh,
    };
    let vis_area = u64::from(vw) * u64::from(vh);
    let full_area = u64::from(fw) * u64::from(fh);
    let vis_tiles = plan.tiles_for(vw, vh);
    if vis_area * 100 < full_area * 85 && vis_tiles < plan.total_tiles {
        return Some(RegionChoice {
            region: vis_region,
            tiles: vis_tiles,
            is_view: true,
        });
    }
    let side = plan.tile_stride.saturating_mul(2).clamp(256, 896);
    let cw = fw.min(side);
    let ch = fh.min(side);
    let center = Region {
        x: (fw - cw) / 2,
        y: (fh - ch) / 2,
        w: cw,
        h: ch,
    };
    let center_tiles = plan.tiles_for(cw, ch);
    (center_tiles < plan.total_tiles).then_some(RegionChoice {
        region: center,
        tiles: center_tiles,
        is_view: false,
    })
}

/// Computes the target display scale (physical screen px per original image px) so an
/// upscaled result is actually visible at native/enlarged detail instead of staying squished
/// into Fit zoom. Never zooms out past `current_scale`.
fn preview_target_scale(
    current_scale: f32,
    vp: (f32, f32),
    region_disp: (f32, f32),
    up_scale: f32,
    is_crop: bool,
) -> f32 {
    if up_scale <= 1.0 {
        return current_scale.max(1.0);
    }
    let fit = (vp.0 * 0.82 / region_disp.0.max(1.0))
        .min(vp.1 * 0.82 / region_disp.1.max(1.0));
    let wanted = if is_crop {
        fit.min(up_scale)
    } else {
        fit.max(2.0_f32.min(up_scale)).min(up_scale)
    };
    wanted.max(current_scale)
}

fn regions_similar(a: Region, b: Region) -> bool {
    a.x.abs_diff(b.x) <= 16
        && a.y.abs_diff(b.y) <= 16
        && a.w.abs_diff(b.w) <= 32
        && a.h.abs_diff(b.h) <= 32
}

/// Estimates remaining upscale time from steady-state tile completions since `first_done`.
fn remaining_eta(
    done: usize,
    total: usize,
    first_done: usize,
    elapsed_since_first: Duration,
) -> Option<Duration> {
    if done <= first_done || done >= total {
        return None;
    }
    let elapsed = elapsed_since_first.as_secs_f64();
    if !elapsed.is_finite() || elapsed <= 0.0 {
        return None;
    }
    let secs = (elapsed / (done - first_done) as f64) * (total - done) as f64;
    if !secs.is_finite() || secs <= 0.0 {
        return None;
    }
    Some(Duration::from_secs_f64(secs))
}

/// Extracts an integer pixel rectangle from a tightly packed RGBA8 buffer.
fn crop_rgba(rgba: &[u8], full_w: u32, full_h: u32, r: Region) -> Vec<u8> {
    let r = r.clamp_to(full_w, full_h);
    let rw = r.w as usize;
    let rh = r.h as usize;
    let fw = full_w as usize;
    let mut out = vec![0u8; rw * rh * 4];
    for y in 0..rh {
        let src_start = ((r.y as usize + y) * fw + r.x as usize) * 4;
        let dst_start = y * rw * 4;
        out[dst_start..dst_start + rw * 4].copy_from_slice(&rgba[src_start..src_start + rw * 4]);
    }
    out
}

/// Maps normalized `[x0, y0, x1, y1]` inside `pic` to logical screen coordinates.
fn sub_rect(pic: Rect, norm: [f32; 4]) -> Rect {
    Rect::new(
        pic.x + pic.w * norm[0],
        pic.y + pic.h * norm[1],
        pic.w * (norm[2] - norm[0]),
        pic.h * (norm[3] - norm[1]),
    )
}

/// What a click or screen reader hits on the upscale bar.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Hit {
    Model,
    RunRegion,
    RunFull,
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
    pub choose: bool,
    pub saving: bool,
    pub failed: bool,
    pub before: bool,
    pub split: bool,
    pub split_at: f32,
    /// Normalized `[x0, y0, x1, y1]` within `pic` when displaying a cropped upscaled patch.
    pub overlay: Option<[f32; 4]>,
    /// Normalized `[x0, y0, x1, y1]` preview guide box on the image (for "Preview center").
    pub guide: Option<[f32; 4]>,
    /// `(tiles, is_view)` for `Hit::RunRegion` (`is_view`: zoomed viewport vs centered patch).
    pub region_choice: Option<(usize, bool)>,
    /// Full-image tile count for `Hit::RunFull`.
    pub full_tiles: Option<usize>,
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
            v.extend([Hit::Before, Hit::Split]);
            if self.overlay.is_some() {
                if self.region_choice.is_some_and(|(_, is_view)| is_view) {
                    v.push(Hit::RunRegion);
                }
                if self.full_tiles.is_some() {
                    v.push(Hit::RunFull);
                }
            }
            v.extend([Hit::Save, Hit::Done]);
        } else if self.choose {
            if self.region_choice.is_some() {
                v.push(Hit::RunRegion);
            }
            if self.full_tiles.is_some() {
                v.push(Hit::RunFull);
            }
            v.push(Hit::Done);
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
            Hit::RunRegion => !self.running && !self.saving && self.region_choice.is_some(),
            Hit::RunFull => !self.running && !self.saving && self.full_tiles.is_some(),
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
            Hit::RunRegion => match self.region_choice {
                Some((tiles, true)) => t!("upscale-upscale-view", tiles = tiles as i64),
                Some((tiles, false)) => t!("upscale-preview-center", tiles = tiles as i64),
                None => String::new(),
            },
            Hit::RunFull => t!(
                "upscale-full-image",
                tiles = self.full_tiles.unwrap_or(1) as i64
            ),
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
    let dst = v.overlay.map_or(pic, |norm| sub_rect(pic, norm));
    let visible_dst = area.intersect(&dst);
    let split_bounds = if visible_dst.w > 1.0 && visible_dst.h > 1.0 {
        visible_dst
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
            dl.rect(dst, 0.0, pal.canvas);
            dl.image(dst, [0.0, 0.0, 1.0, 1.0], tex_id, 0.0);
            dl.pop_clip();
        }
    }

    // Frame a cropped upscaled patch (when ready) or the center preview guide (when choosing).
    let frame_rect = if v.ready && v.overlay.is_some() {
        Some(dst)
    } else if v.choose {
        v.guide.map(|norm| sub_rect(pic, norm))
    } else {
        None
    };
    if let Some(fr) = frame_rect
        && fr.w > 2.0
        && fr.h > 2.0
    {
        dl.push_clip(area);
        dl.stroke_rect(fr, 0.0, pal.accent.with_alpha(0.75), 1.5);
        dl.pop_clip();
    }

    // Draw the split divider and handle underneath the floating toolbar card so the line never
    // cuts across the toolbar text, while the Original / Upscaled chips sit right below the bar.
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
        dl.pop_clip();
        split_line = Some((mid, split_bounds));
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
                || (*h == Hit::RunRegion && v.choose)
                || (*h == Hit::Done && !v.choose),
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
    if show_split {
        dl.push_clip(area);
        let (bx, ax) = if rtl {
            (mid + 8.0 * g, mid - 8.0 * g)
        } else {
            (mid - 8.0 * g, mid + 8.0 * g)
        };
        chip(dl, text, pal, &t!("upscale-original"), (bx, chip_top), ts, !rtl);
        chip(dl, text, pal, &t!("upscale-upscaled"), (ax, chip_top), ts, rtl);
        dl.pop_clip();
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
        Hit::RunRegion => 8,
        Hit::RunFull => 9,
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

/// Completed upscaled image (full photo or cropped region) kept in RAM for live preview and Save copy….
struct UpscaledImage {
    region: Region,
    full_w: u32,
    full_h: u32,
    w: u32,
    h: u32,
    rgba: Arc<Vec<u8>>,
    model_name: String,
    on_gpu: bool,
    elapsed: Duration,
}

impl UpscaledImage {
    fn is_crop(&self) -> bool {
        !self.region.is_full(self.full_w, self.full_h)
    }
}

/// An in-flight upscale job on `"ai-upscale-view"`.
struct Running {
    job_id: u64,
    cancel: CancelToken,
    progress: Arc<(AtomicUsize, AtomicUsize)>,
    shown_progress: (usize, usize),
    /// `(timestamp, done_count)` recorded on the first completed tile, excluding decode and
    /// model-load time from the steady-state ETA.
    first_tile: Option<(Instant, usize)>,
}

/// Viewer zoom/pan captured before auto-zooming onto an upscaled result so closing restores it.
#[derive(Clone, Copy, Debug)]
struct SavedView {
    mode: ZoomMode,
    scale: f32,
    center: (f32, f32),
}

/// Active viewer upscale session.
pub(super) struct Session {
    image_id: ImageId,
    path: PathBuf,
    orient: Orientation,
    full_dims: (u32, u32),
    decode_session: Arc<dyn DecodeSession>,
    source: Option<Arc<SourceRgba>>,
    /// Installed `(manifest_id, display_name)` pairs.
    models: Vec<(String, String)>,
    model_idx: usize,
    /// Header-only cost plan for the currently selected model on `full_dims`.
    plan: Option<UpscalePlan>,
    last_region: Region,
    running: Option<Running>,
    result: Option<UpscaledImage>,
    needs_upload: bool,
    error: Option<String>,
    before: bool,
    split: bool,
    split_at: f32,
    split_drag: bool,
    first_result_shown: bool,
    saved_view: SavedView,
    auto_zoomed: bool,
    saving: bool,
    focus: Option<usize>,
    drawn: Drawn,
}

impl Session {
    fn is_large(&self) -> bool {
        self.plan
            .as_ref()
            .is_some_and(|p| p.total_tiles > AUTO_RUN_MAX_TILES)
    }
}

enum Done {
    Upscaled {
        job_id: u64,
        region: Region,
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

/// Default filename offered in Save copy… (`photo.jpg` → `photo-upscaled.png` or
/// `photo-upscaled-crop.png`).
fn default_save_name(path: &Path, is_crop: bool) -> String {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("image");
    if is_crop {
        format!("{stem}-upscaled-crop.png")
    } else {
        format!("{stem}-upscaled.png")
    }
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
        let full_dims = img
            .info
            .as_ref()
            .map(|i| orient.display_size(i.width, i.height))
            .unwrap_or_else(|| {
                let (dw, dh) = self.view.display_size();
                (dw.round().max(1.0) as u32, dh.round().max(1.0) as u32)
            });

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

        let plan = ai_upscale::plan_info(
            models.first().map(|(id, _)| id.as_str()),
            full_dims.0,
            full_dims.1,
        );
        let full_region = Region::full(full_dims.0, full_dims.1);
        let auto_start = plan
            .as_ref()
            .is_none_or(|p| p.total_tiles <= AUTO_RUN_MAX_TILES);

        let saved_view = SavedView {
            mode: self.view.mode,
            scale: self.view.target_scale(),
            center: self.view.center(),
        };

        // Keep viewer tools mutually exclusive.
        self.sheets_close();
        self.upscale.open = Some(Session {
            image_id: id,
            path,
            orient,
            full_dims,
            decode_session,
            source: None,
            models,
            model_idx: 0,
            plan,
            last_region: full_region,
            running: None,
            result: None,
            needs_upload: false,
            error: None,
            before: false,
            split: false,
            split_at: 0.5,
            split_drag: false,
            first_result_shown: false,
            saved_view,
            auto_zoomed: false,
            saving: false,
            focus: None,
            drawn: Drawn::default(),
        });
        if auto_start {
            self.upscale_start(full_region);
        } else {
            self.redraw = true;
        }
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
        if let Some(o) = self.upscale.open.take() {
            if let Some(run) = o.running {
                run.cancel.cancel();
            }
            if o.auto_zoomed && self.current_id() == Some(o.image_id) {
                match o.saved_view.mode {
                    ZoomMode::Fit => self.view.zoom_fit(),
                    ZoomMode::Fill => self.view.zoom_fill(),
                    ZoomMode::FitWidth => self.view.zoom_fit_side(true, false),
                    ZoomMode::FitHeight => self.view.zoom_fit_side(false, false),
                    ZoomMode::Free => {
                        self.view.zoom_to(o.saved_view.scale, None);
                        self.view.center_on(o.saved_view.center, true);
                    }
                }
            }
        }
        ai_upscale::release_cached();
        if let Some(t) = self.upscale.tex.take() {
            self.upscale.retired.push(t.id);
        }
        self.redraw = true;
    }

    /// Starts (or restarts) upscaling `requested_region` of the open image with the selected model.
    fn upscale_start(&mut self, requested_region: Region) {
        let Some(o) = self.upscale.open.as_mut() else {
            return;
        };
        if let Some(prev) = o.running.take() {
            prev.cancel.cancel();
        }
        o.error = None;
        o.focus = None;
        o.last_region = requested_region;
        self.upscale.next_job += 1;
        let job_id = self.upscale.next_job;
        let cancel = CancelToken::new();
        let progress = Arc::new((AtomicUsize::new(0), AtomicUsize::new(0)));
        o.running = Some(Running {
            job_id,
            cancel: cancel.clone(),
            progress: progress.clone(),
            shown_progress: (0, 0),
            first_tile: None,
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
            let decoded: Result<Option<Arc<SourceRgba>>, String> = match cached_source {
                Some(src) => Ok(Some(src)),
                None => match decode_session
                    .decode(&DecodeRequest::full(1), &cancel)
                    .map_err(|e| crate::error_text::reason(&e))
                {
                    Ok(_) if cancel.is_cancelled() => Ok(None),
                    Ok(raster) => {
                        let (w, h, rgba) = crate::clipboard::oriented_rgba(&raster, orient);
                        Ok(Some(Arc::new(SourceRgba {
                            w: w as u32,
                            h: h as u32,
                            rgba,
                        })))
                    }
                    Err(e) => Err(e),
                },
            };
            let (source, actual_region, result) = match decoded {
                Ok(Some(src)) => {
                    let actual = requested_region.clamp_to(src.w, src.h);
                    let pixels: Cow<'_, [u8]> = if actual.is_full(src.w, src.h) {
                        Cow::Borrowed(&src.rgba)
                    } else {
                        Cow::Owned(crop_rgba(&src.rgba, src.w, src.h, actual))
                    };
                    let r = ai_upscale::upscale_once(
                        Some(&model_id),
                        gpu,
                        threads,
                        &pixels,
                        actual.w,
                        actual.h,
                        &cancel,
                        |done, total| {
                            progress.0.store(done, Ordering::Relaxed);
                            progress.1.store(total, Ordering::Relaxed);
                            wake();
                        },
                    );
                    (Some(src), actual, r)
                }
                Ok(None) => (None, requested_region, Ok(None)),
                Err(e) => (None, requested_region, Err(e)),
            };
            let _ = tx.send(Done::Upscaled {
                job_id,
                region: actual_region,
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
        let name = default_save_name(&o.path, res.is_crop());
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
                    region,
                    source,
                    result,
                } => {
                    let Some(o) = self.upscale.open.as_mut() else {
                        continue;
                    };
                    if let Some(src) = source
                        && o.source.is_none()
                    {
                        o.full_dims = (src.w, src.h);
                        if let Some(p) = o.plan.as_mut() {
                            p.total_tiles = p.tiles_for(src.w, src.h);
                            p.out_w = src.w.saturating_mul(p.scale);
                            p.out_h = src.h.saturating_mul(p.scale);
                        }
                        o.source = Some(src);
                    }
                    if o.running.as_ref().is_none_or(|r| r.job_id != job_id) {
                        continue;
                    }
                    o.running = None;
                    match result {
                        Ok(Some(out)) => {
                            let (full_w, full_h) =
                                o.source.as_ref().map_or(o.full_dims, |s| (s.w, s.h));
                            let is_crop = !region.is_full(full_w, full_h);
                            let up_scale = (out.width as f32 / region.w.max(1) as f32).max(1.0);
                            o.result = Some(UpscaledImage {
                                region,
                                full_w,
                                full_h,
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
                            o.focus = None;
                            if !o.first_result_shown {
                                o.split = true;
                                o.first_result_shown = true;
                            }
                            let (dw, dh) = self.view.display_size();
                            let vp = self.view.viewport;
                            let region_disp = (
                                region.w as f32 / full_w.max(1) as f32 * dw,
                                region.h as f32 / full_h.max(1) as f32 * dh,
                            );
                            let target = preview_target_scale(
                                self.view.target_scale(),
                                (vp.w, vp.h),
                                region_disp,
                                up_scale,
                                is_crop,
                            );
                            if target > self.view.target_scale() + 0.05 {
                                o.auto_zoomed = true;
                                self.view.zoom_to(target, None);
                                if is_crop {
                                    let cx = (region.x as f32 + region.w as f32 * 0.5)
                                        / full_w.max(1) as f32
                                        * dw;
                                    let cy = (region.y as f32 + region.h as f32 * 0.5)
                                        / full_h.max(1) as f32
                                        * dh;
                                    self.view.center_on((cx, cy), true);
                                }
                            }
                            announce = self.upscale_view().map(|v| v.status);
                        }
                        Ok(None) => {
                            // Cancelled.
                        }
                        Err(e) => {
                            o.error = Some(e);
                            o.focus = None;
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
                if run.first_tile.is_none() && cur.0 > 0 {
                    run.first_tile = Some((Instant::now(), cur.0));
                }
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
        let vis = self.view.visible_display();
        let disp = self.view.display_size();
        let raw_choice = o
            .plan
            .as_ref()
            .and_then(|p| choose_region(vis, disp, o.full_dims, p));
        let choose = o.running.is_none() && o.result.is_none() && o.error.is_none();
        let region_choice = if choose {
            raw_choice.map(|c| (c.tiles, c.is_view))
        } else if let Some(res) = &o.result
            && res.is_crop()
        {
            raw_choice
                .filter(|c| c.is_view && !regions_similar(c.region, res.region))
                .map(|c| (c.tiles, true))
        } else {
            None
        };
        let guide = if choose {
            raw_choice
                .filter(|c| !c.is_view)
                .map(|c| c.region.normalized(o.full_dims.0, o.full_dims.1))
        } else {
            None
        };
        let overlay = o
            .result
            .as_ref()
            .filter(|res| res.is_crop())
            .map(|res| res.region.normalized(res.full_w, res.full_h));
        let full_tiles = if choose || overlay.is_some() {
            o.plan.as_ref().map(|p| p.total_tiles)
        } else {
            None
        };
        let status = if o.saving {
            t!("upscale-saving")
        } else if let Some(run) = &o.running {
            let (done, total) = run.shown_progress;
            if total > 0 {
                let done_clamped = done.min(total);
                let eta = run.first_tile.and_then(|(at, first_done)| {
                    remaining_eta(done_clamped, total, first_done, at.elapsed())
                });
                if let Some(left) = eta {
                    t!(
                        "upscale-progress-eta",
                        model = active_name.clone(),
                        done = loc.integer(done_clamped as i64),
                        total = loc.integer(total as i64),
                        time = super::convert::eta_text(left)
                    )
                } else {
                    t!(
                        "upscale-progress",
                        model = active_name.clone(),
                        done = loc.integer(done_clamped as i64),
                        total = loc.integer(total as i64)
                    )
                }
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
            if res.w != res.region.w || res.h != res.region.h {
                t!(
                    "upscale-ready-scaled",
                    model = res.model_name.clone(),
                    sw = loc.integer(i64::from(res.region.w)),
                    sh = loc.integer(i64::from(res.region.h)),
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
        } else if let Some(plan) = &o.plan {
            if plan.out_w != o.full_dims.0 || plan.out_h != o.full_dims.1 {
                t!(
                    "upscale-large-scaled",
                    sw = loc.integer(i64::from(o.full_dims.0)),
                    sh = loc.integer(i64::from(o.full_dims.1)),
                    w = loc.integer(i64::from(plan.out_w)),
                    h = loc.integer(i64::from(plan.out_h))
                )
            } else {
                t!(
                    "upscale-large-same",
                    w = loc.integer(i64::from(o.full_dims.0)),
                    h = loc.integer(i64::from(o.full_dims.1))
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
            choose,
            saving: o.saving,
            failed: o.error.is_some(),
            before: o.before,
            split: o.split,
            split_at: o.split_at,
            overlay,
            guide,
            region_choice,
            full_tiles,
            status,
            focus: o.focus,
        })
    }

    fn upscale_hit(&mut self, h: Hit) {
        match h {
            Hit::Model => {
                let next = self.upscale.open.as_mut().and_then(|o| {
                    if o.models.len() <= 1 {
                        return None;
                    }
                    o.model_idx = (o.model_idx + 1) % o.models.len();
                    let id = o.models[o.model_idx].0.clone();
                    o.plan = ai_upscale::plan_info(Some(&id), o.full_dims.0, o.full_dims.1);
                    let was_choosing =
                        o.running.is_none() && o.result.is_none() && o.error.is_none();
                    if was_choosing && o.is_large() {
                        None
                    } else if was_choosing {
                        Some(Region::full(o.full_dims.0, o.full_dims.1))
                    } else if let Some(res) = &o.result
                        && o.running.is_none()
                    {
                        Some(res.region)
                    } else {
                        Some(o.last_region)
                    }
                });
                if let Some(region) = next {
                    self.upscale_start(region);
                }
            }
            Hit::RunRegion => {
                let vis = self.view.visible_display();
                let disp = self.view.display_size();
                let region = self
                    .upscale
                    .open
                    .as_ref()
                    .and_then(|o| {
                        o.plan
                            .as_ref()
                            .and_then(|p| choose_region(vis, disp, o.full_dims, p))
                    })
                    .map(|c| c.region);
                if let Some(r) = region {
                    self.upscale_start(r);
                }
            }
            Hit::RunFull => {
                if let Some(dims) = self.upscale.open.as_ref().map(|o| o.full_dims) {
                    self.upscale_start(Region::full(dims.0, dims.1));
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
                    .is_some_and(|o| o.result.is_some() || o.is_large());
                if keep {
                    if let Some(o) = self.upscale.open.as_mut() {
                        if let Some(run) = o.running.take() {
                            run.cancel.cancel();
                        }
                        o.focus = None;
                    }
                } else {
                    self.upscale_close();
                }
            }
            Hit::Retry => {
                if let Some(region) = self.upscale.open.as_ref().map(|o| o.last_region) {
                    self.upscale_start(region);
                }
            }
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
            Key::Named(NamedKey::Enter)
                if v.choose && focus.is_none() && v.enabled(Hit::RunRegion) =>
            {
                self.upscale_hit(Hit::RunRegion);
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
            choose: false,
            saving: false,
            failed: false,
            before: false,
            split: true,
            split_at: 0.5,
            overlay: None,
            guide: None,
            region_choice: None,
            full_tiles: None,
            status: "1,200 × 800 → 4,800 × 3,200 · 2.4 s (GPU)".into(),
            focus: None,
        }
    }

    fn sample_choose_view() -> UpscaleView {
        UpscaleView {
            model_name: "4× Nomos WebPhoto".into(),
            model_count: 2,
            running: false,
            ready: false,
            choose: true,
            saving: false,
            failed: false,
            before: false,
            split: false,
            split_at: 0.5,
            overlay: None,
            guide: Some([0.45, 0.41, 0.55, 0.59]),
            region_choice: Some((16, false)),
            full_tiles: Some(943),
            status: "Large image: 7,728 × 4,347 → 30,912 × 17,388. Zoom in to upscale a smaller area."
                .into(),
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
        // Cropped ready state offers Full image (and Upscale view when moved to a new viewport).
        v.overlay = Some([0.4, 0.4, 0.6, 0.6]);
        v.full_tiles = Some(943);
        assert_eq!(
            v.focusables(),
            vec![
                Hit::Before,
                Hit::Split,
                Hit::RunFull,
                Hit::Save,
                Hit::Done
            ]
        );
        v.region_choice = Some((12, true));
        assert_eq!(
            v.focusables(),
            vec![
                Hit::Before,
                Hit::Split,
                Hit::RunRegion,
                Hit::RunFull,
                Hit::Save,
                Hit::Done
            ]
        );
        v.running = true;
        assert_eq!(v.focusables(), vec![Hit::Stop]);
        v.model_count = 2;
        assert_eq!(v.focusables(), vec![Hit::Model, Hit::Stop]);
        v.running = false;
        v.ready = false;
        v.failed = true;
        assert_eq!(v.focusables(), vec![Hit::Model, Hit::Retry, Hit::Done]);

        let choose = sample_choose_view();
        assert_eq!(
            choose.focusables(),
            vec![Hit::Model, Hit::RunRegion, Hit::RunFull, Hit::Done]
        );
    }

    #[test]
    fn remaining_eta_excludes_first_tile_and_bounds_edges() {
        assert_eq!(remaining_eta(0, 10, 1, Duration::from_secs(2)), None);
        assert_eq!(remaining_eta(1, 10, 1, Duration::from_secs(2)), None);
        assert_eq!(remaining_eta(10, 10, 1, Duration::from_secs(9)), None);
        let left = remaining_eta(3, 13, 1, Duration::from_secs(1)).unwrap();
        assert!((left.as_secs_f64() - 5.0).abs() < 1e-6);
    }

    #[test]
    fn choose_region_switches_between_center_preview_and_zoomed_view() {
        let plan = UpscalePlan {
            scale: 4,
            tile_stride: 192,
            total_tiles: 41 * 23,
            out_w: 7728 * 4,
            out_h: 4347 * 4,
        };
        // At Fit (entire image visible): offers fast centered 384×384 (4-tile) preview patch.
        let fit = choose_region((0.0, 0.0, 7728.0, 4347.0), (7728.0, 4347.0), (7728, 4347), &plan)
            .expect("center choice");
        assert!(!fit.is_view);
        assert_eq!(fit.tiles, 4);
        assert_eq!(fit.region.w, 384);
        assert_eq!(fit.region.h, 384);
        assert_eq!(fit.region.x, (7728 - 384) / 2);
        assert_eq!(fit.region.y, (4347 - 384) / 2);

        // Zoomed into a 700×500 detail window: offers Upscale view on that exact crop.
        let zoom = choose_region(
            (2000.0, 1000.0, 2700.0, 1500.0),
            (7728.0, 4347.0),
            (7728, 4347),
            &plan,
        )
        .expect("view choice");
        assert!(zoom.is_view);
        assert_eq!(
            zoom.region,
            Region {
                x: 2000,
                y: 1000,
                w: 700,
                h: 500
            }
        );
        assert_eq!(zoom.tiles, plan.tiles_for(700, 500));
    }

    #[test]
    fn preview_target_scale_zooms_to_visible_detail() {
        // Small 320×180 photo at 100% (1.0) upscaled 4× enlarges cleanly to full 4× (1280×720).
        let s = preview_target_scale(1.0, (2800.0, 1800.0), (320.0, 180.0), 4.0, false);
        assert!((s - 4.0).abs() < 1e-4);

        // 384×384 center crop of a 34 MP photo viewed at Fit (0.2) zooms to ~3.84× (~1:1 upscaled).
        let s = preview_target_scale(0.2, (2800.0, 1800.0), (384.0, 384.0), 4.0, true);
        assert!(s > 3.5 && s <= 4.0);

        // Already zoomed tightly at 5.0×: never zooms out.
        let s = preview_target_scale(5.0, (2800.0, 1800.0), (384.0, 384.0), 4.0, true);
        assert!((s - 5.0).abs() < 1e-4);

        // 1× compression repair at Fit (0.2) zooms to 100% (1.0) so artifacts are visible.
        let s = preview_target_scale(0.2, (2800.0, 1800.0), (4000.0, 3000.0), 1.0, false);
        assert!((s - 1.0).abs() < 1e-4);
    }

    #[test]
    fn crop_rgba_and_sub_rect_align_pixels_exactly() {
        // 4×3 image where pixel (x, y) stores [x, y, x+y, 255].
        let mut rgba = Vec::new();
        for y in 0u8..3 {
            for x in 0u8..4 {
                rgba.extend_from_slice(&[x, y, x + y, 255]);
            }
        }
        let r = Region {
            x: 1,
            y: 1,
            w: 2,
            h: 2,
        };
        let cropped = crop_rgba(&rgba, 4, 3, r);
        assert_eq!(
            cropped,
            vec![
                1, 1, 2, 255, 2, 1, 3, 255, // row y=1
                1, 2, 3, 255, 2, 2, 4, 255, // row y=2
            ]
        );
        let pic = Rect::new(100.0, 50.0, 400.0, 300.0);
        let dst = sub_rect(pic, r.normalized(4, 3));
        assert!((dst.x - 200.0).abs() < 1e-4);
        assert!((dst.y - 150.0).abs() < 1e-4);
        assert!((dst.w - 200.0).abs() < 1e-4);
        assert!((dst.h - 200.0).abs() < 1e-4);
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
            default_save_name(Path::new("/photos/IMG_001.jpg"), false),
            "IMG_001-upscaled.png"
        );
        assert_eq!(
            default_save_name(Path::new("/photos/IMG_001.jpg"), true),
            "IMG_001-upscaled-crop.png"
        );
        assert_eq!(
            default_save_name(Path::new("/photos/noext"), false),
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
        for v in [sample_view(), sample_choose_view()] {
            for h in v.focusables() {
                assert_eq!(target(A11Y_BASE + node(h), &v), Some(h));
            }
            assert_eq!(target(A11Y_BASE, &v), None);
        }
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
                for (tag, v, want_split) in [
                    ("ready", sample_view(), true),
                    ("choose", sample_choose_view(), false),
                ] {
                    let mut dl = DrawList::new(1.0);
                    let mut text = Text::new();
                    let d = draw(
                        &mut dl,
                        &mut text,
                        &pal,
                        &v,
                        Some(TexId(1)),
                        pic,
                        area,
                        rtl,
                        1.0,
                    );
                    assert_eq!(d.hits.len(), v.focusables().len());
                    assert_eq!(d.split_line.is_some(), want_split);
                    for (r, _) in &d.hits {
                        assert!(d.bar.contains((r.center().0, r.center().1)));
                    }
                    let mut tree = super::super::a11y_audit::window((area.w, area.h), 1.0);
                    a11y(&mut tree, &v, &d, 1.0);
                    super::super::a11y_audit::expect_clean(
                        &format!("upscale-{tag}-{name}"),
                        &tree,
                        rtl,
                    );
                }
            });
        }
    }
}

//! Local AI upscaling and compression repair for Batch Convert and Develop Export.
//!
//! Wraps [`specular_ai::upscale::Upscaler`] as a [`specular_convert::PixelUpscaler`] sharing
//! the app's GPU context (checked against the CPU via [`specular_ai::upscale::choose_gpu`])
//! and serialising network runs behind a mutex so a multi-threaded convert batch never
//! duplicates weights or exceeds GPU VRAM while decoding and encoding stay parallel.
//!
//! Model curation and clean-room architecture wiring follow Sebastian Solano's RePixel
//! (<https://github.com/juansebsol/re-pixel>, MIT OR Apache-2.0).

use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use parking_lot::Mutex;
use specular_ai::upscale::{self as aiu, UpscaleModel, Upscaler};
use specular_convert::PixelUpscaler;
use specular_core::CancelToken;
use specular_gfx::wgpu;
use specular_i18n::t;
use specular_infer::gpu::Context;
use specular_infer::safetensors::SafeTensorsFile;
use specular_infer::upscale::Arch;

/// Default denoise blend strength for `realesr-general-x4v3` when its weak-denoise sibling is
/// installed (`0.0` = weak denoise, `1.0` = strong denoise).
const DEFAULT_DENOISE: f32 = 0.5;

/// Dedicated compute GPU context for heavy AI upscaling, isolated from the window's surface
/// `wgpu::Device` so multi-second compute tiles never block `Surface::configure` or UI frames
/// (and compiled WGSL pipelines stay warm across runs).
fn dedicated_context(fallback: Option<(wgpu::Device, wgpu::Queue)>) -> Option<Context> {
    // Respect callers that explicitly requested CPU-only / headless operation.
    fallback.as_ref()?;
    static DEDICATED: OnceLock<Mutex<Option<Context>>> = OnceLock::new();
    let slot = DEDICATED.get_or_init(|| Mutex::new(None));
    let mut guard = slot.lock();
    if let Some(ctx) = guard.as_ref()
        && !ctx.is_lost()
    {
        return Some(ctx.clone());
    }
    match specular_gfx::Gpu::new() {
        Ok(gpu) => {
            let ctx = Context::new(&gpu.device, &gpu.queue);
            *guard = Some(ctx.clone());
            Some(ctx)
        }
        Err(e) => {
            specular_log::warn!(
                target: specular_log::GPU,
                "ai: upscale dedicated GPU device unavailable ({e}); sharing window device"
            );
            drop(guard);
            let mut session = super::device::Session::new(fallback);
            session.context().cloned()
        }
    }
}

/// Header-only cost estimate for an installed upscale model (scale, tile stride, output size).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct UpscalePlan {
    pub scale: u32,
    pub tile_stride: u32,
    pub total_tiles: usize,
    pub out_w: u32,
    pub out_h: u32,
}

impl UpscalePlan {
    /// Tile count to upscale a `w × h` pixel region with this model's tiling stride.
    pub(crate) fn tiles_for(&self, w: u32, h: u32) -> usize {
        let s = self.tile_stride.max(1) as usize;
        (w.max(1) as usize).div_ceil(s) * (h.max(1) as usize).div_ceil(s)
    }
}

/// Reads only the safetensors JSON header of `prefer` (or the primary installed upscale model)
/// to report its scale, tile stride, and tile count for a `w × h` image without loading weights.
pub(crate) fn plan_info(prefer: Option<&str>, w: u32, h: u32) -> Option<UpscalePlan> {
    let manifest = specular_ai::Manifest::load();
    let data = specular_settings::Locations::detect().data_dir;
    let store = specular_ai::install::Store::new(&data);
    let prefer = prefer.filter(|s| !s.trim().is_empty());
    let model = aiu::find(&manifest, store.root(), &store.installed(), prefer)?;
    let st = SafeTensorsFile::open(&model.path).ok()?;
    let arch = Arch::from_header(&st.header).ok()?;
    let scale = arch.scale() as u32;
    let tiling = arch.tiling();
    let tile_stride = tiling.stride().max(1) as u32;
    let (cx, cy) = tiling.cells(w.max(1) as usize, h.max(1) as usize);
    Some(UpscalePlan {
        scale,
        tile_stride,
        total_tiles: cx * cy,
        out_w: w.saturating_mul(scale),
        out_h: h.saturating_mul(scale),
    })
}

/// Result of a one-off live viewer AI upscale.
pub(crate) struct UpscaleOutput {
    pub rgba: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub model_name: String,
    pub on_gpu: bool,
    pub elapsed: Duration,
}

/// Every installed Upscale model (primary tier model first, then add-ons).
pub(crate) fn installed() -> Vec<UpscaleModel> {
    let data = specular_settings::Locations::detect().data_dir;
    let store = specular_ai::install::Store::new(&data);
    aiu::find_all(
        &specular_ai::Manifest::load(),
        store.root(),
        &store.installed(),
    )
}

/// `(manifest id, display name)` pairs of installed Upscale models for dialog steppers.
pub(crate) fn model_options() -> Vec<(String, String)> {
    installed().into_iter().map(|m| (m.id, m.name)).collect()
}

struct LoadedUpscaler {
    net: Upscaler,
    model_name: String,
    min_memory_mb: u64,
}

fn load_upscaler(
    prefer: Option<&str>,
    gpu: Option<(wgpu::Device, wgpu::Queue)>,
    threads: usize,
) -> Result<LoadedUpscaler, String> {
    let manifest = specular_ai::Manifest::load();
    let data = specular_settings::Locations::detect().data_dir;
    let store = specular_ai::install::Store::new(&data);
    let prefer = prefer.filter(|s| !s.trim().is_empty());
    let Some(model) = aiu::find(&manifest, store.root(), &store.installed(), prefer) else {
        return Err(t!("convert-ai-upscale-missing"));
    };
    let model_name = model.name.clone();
    let min_memory_mb = manifest
        .model(&model.id)
        .map_or(512, |m| u64::from(m.runtime.min_memory_mb));
    let dedicated = dedicated_context(gpu);
    let ctx = aiu::choose_gpu(dedicated.as_ref(), specular_core::paths::selector()).cloned();
    let net = Upscaler::new(model, DEFAULT_DENOISE, ctx.as_ref(), threads.clamp(1, 8))
        .map_err(|e| e.to_string())?;
    let scale = net.scale() as u32;
    let id = net.id().to_owned();
    let on_gpu = net.on_gpu();
    specular_log::info!(
        target: specular_log::JOBS,
        "ai: upscale loaded {id} ({scale}×) on the {}",
        if on_gpu { "GPU" } else { "CPU" }
    );
    Ok(LoadedUpscaler {
        net,
        model_name,
        min_memory_mb,
    })
}

/// Loads the chosen (or primary) installed Local AI upscale model into a reusable
/// [`PixelUpscaler`]. Call off the UI thread.
pub(crate) fn make_upscaler(
    prefer: Option<&str>,
    gpu: Option<(wgpu::Device, wgpu::Queue)>,
    threads: usize,
) -> Result<Arc<dyn PixelUpscaler>, String> {
    let LoadedUpscaler {
        net, min_memory_mb, ..
    } = load_upscaler(prefer, gpu, threads)?;
    let scale = net.scale() as u32;
    Ok(Arc::new(AppUpscaler {
        scale,
        min_memory_mb,
        net: Mutex::new(net),
    }))
}

/// Runs one installed Local AI upscale model on an RGBA8 image off the UI thread,
/// reporting tile progress `(done, total)` via `on_tile`. Returns `Ok(None)` when cancelled.
#[allow(clippy::too_many_arguments)]
pub(crate) fn upscale_once(
    prefer: Option<&str>,
    gpu: Option<(wgpu::Device, wgpu::Queue)>,
    threads: usize,
    rgba: &[u8],
    w: u32,
    h: u32,
    cancel: &CancelToken,
    mut on_tile: impl FnMut(usize, usize),
) -> Result<Option<UpscaleOutput>, String> {
    if cancel.is_cancelled() {
        return Ok(None);
    }
    let LoadedUpscaler {
        mut net,
        model_name,
        min_memory_mb,
    } = load_upscaler(prefer, gpu, threads)?;
    if cancel.is_cancelled() {
        return Ok(None);
    }
    let need = aiu::memory_needed(min_memory_mb, net.tiling(), net.scale(), w as usize);
    let _hold = specular_core::budget::reserve(need).map_err(|e| e.to_string())?;
    let t0 = Instant::now();
    let res = net
        .upscale_rgba8(rgba, w as usize, h as usize, &mut |done, total| {
            on_tile(done, total);
            !cancel.is_cancelled()
        })
        .map_err(|e| e.to_string())?;
    let Some((out, ow, oh)) = res else {
        return Ok(None);
    };
    let elapsed = t0.elapsed();
    let on_gpu = net.on_gpu();
    specular_log::info!(
        target: specular_log::JOBS,
        "ai: upscale {} {}×{} → {}×{} in {:.1} s on the {}",
        net.id(),
        w,
        h,
        ow,
        oh,
        elapsed.as_secs_f64(),
        if on_gpu { "GPU" } else { "CPU" }
    );
    Ok(Some(UpscaleOutput {
        rgba: out,
        width: ow as u32,
        height: oh as u32,
        model_name,
        on_gpu,
        elapsed,
    }))
}

struct AppUpscaler {
    scale: u32,
    min_memory_mb: u64,
    net: Mutex<Upscaler>,
}

impl PixelUpscaler for AppUpscaler {
    fn applies(&self, w: u32, h: u32, target_w: u32, target_h: u32) -> bool {
        self.scale == 1 || target_w > w || target_h > h
    }

    fn upscale_rgba8(
        &self,
        rgba: &[u8],
        w: u32,
        h: u32,
        _target_w: u32,
        _target_h: u32,
        cancel: &CancelToken,
    ) -> Result<Option<(Vec<u8>, u32, u32)>, String> {
        if cancel.is_cancelled() {
            return Ok(None);
        }
        let mut net = self.net.lock();
        if cancel.is_cancelled() {
            return Ok(None);
        }
        let need = aiu::memory_needed(self.min_memory_mb, net.tiling(), net.scale(), w as usize);
        let _hold = specular_core::budget::reserve(need).map_err(|e| e.to_string())?;
        let t0 = Instant::now();
        let res = net
            .upscale_rgba8(rgba, w as usize, h as usize, &mut |_done, _total| {
                !cancel.is_cancelled()
            })
            .map_err(|e| e.to_string())?;
        if let Some((out, ow, oh)) = res {
            specular_log::info!(
                target: specular_log::JOBS,
                "ai: upscale {} {}×{} → {}×{} in {:.1} s on the {}",
                net.id(),
                w,
                h,
                ow,
                oh,
                t0.elapsed().as_secs_f64(),
                if net.on_gpu() { "GPU" } else { "CPU" }
            );
            Ok(Some((out, ow as u32, oh as u32)))
        } else {
            Ok(None)
        }
    }
}

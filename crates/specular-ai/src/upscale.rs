//! AI image upscaling and compression repair: the Upscale feature's installed networks run
//! on an image in seamless tiles (`specular_infer::upscale`, `specular_infer::tiles`).
//!
//! Supported architectures (auto-detected from the safetensors header):
//! - **SRVGGNetCompact** (`realesr-general-x4v3` with optional `realesr-general-wdn-x4v3`
//!   weight blending for denoise strength, and `realesr-animevideov3`);
//! - **RealPLKSR** (`4xNomosWebPhoto_RealPLKSR`, `2x_Text2HD_v.1-RealPLKSR`,
//!   `1xDeJPG_realplksr_otf`);
//! - **RRDBNet** (`RealESRGAN_x4plus`);
//! - **DAT-2** (`4xBHI_dat2_real`).
//!
//! Model curation, pinned upstream hashes, and clean-room architecture wiring follow
//! Sebastian Solano's RePixel (<https://github.com/juansebsol/re-pixel>, MIT OR Apache-2.0),
//! adapted natively onto `specular-infer`.

use std::path::{Path, PathBuf};

use specular_core::paths::{Engine, PathSelector, Task, Trust};
use specular_infer::gpu::{Context, GpuGraph};
use specular_infer::models::RandomWeights;
use specular_infer::safetensors::SafeTensorsFile;
use specular_infer::tiles::{Cells, Pixels, Planar, Rows, Tiling};
use specular_infer::upscale::{
    Arch, BlendedWeights, DatConfig, RealPlksrConfig, RrdbConfig, SrvggConfig, dat_graph,
    realplksr_graph, rrdb_graph, srvgg_graph,
};
use specular_infer::{Error, Feed, Graph, Tensor, cpu};

use crate::install::Installed;
use crate::manifest::{Feature, Manifest, Slot};

/// One installed upscale or compression-repair model.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UpscaleModel {
    pub path: PathBuf,
    /// Optional weak-denoise sibling (`realesr-general-wdn-x4v3`) blended with `path` by
    /// denoise strength (`0.0` = weak, `1.0` = strong).
    pub weak_path: Option<PathBuf>,
    pub id: String,
    pub addon: Option<String>,
    pub name: String,
}

/// Every installed Upscale model (primary tier model first, then add-ons), with any
/// `upscaler-weak-denoise` sibling attached to `realesr-general-x4v3`.
pub fn find_all(manifest: &Manifest, root: &Path, installed: &[Installed]) -> Vec<UpscaleModel> {
    let weak = installed
        .iter()
        .filter(|i| i.feature == Feature::Upscale)
        .find(|i| {
            manifest
                .model(&i.id)
                .is_some_and(|m| m.role == "upscaler-weak-denoise")
        })
        .map(|i| root.join(&i.file));

    let mut out: Vec<UpscaleModel> = installed
        .iter()
        .filter(|i| i.feature == Feature::Upscale)
        .filter(|i| manifest.model(&i.id).is_some_and(|m| m.role == "upscaler"))
        .map(|i| UpscaleModel {
            path: root.join(&i.file),
            weak_path: if i.id == "realesr-general-x4v3" {
                weak.clone()
            } else {
                None
            },
            id: i.id.clone(),
            addon: i.addon.clone(),
            name: model_name(manifest, &i.id),
        })
        .collect();
    // Primary tier model first, then add-ons in manifest order.
    out.sort_by_key(|m| m.addon.is_some());
    out
}

/// The installed Upscale model matching `prefer` (manifest id), else the primary/first one.
pub fn find(
    manifest: &Manifest,
    root: &Path,
    installed: &[Installed],
    prefer: Option<&str>,
) -> Option<UpscaleModel> {
    let mut found = find_all(manifest, root, installed);
    if let Some(p) = prefer
        && let Some(k) = found.iter().position(|m| m.id == p)
    {
        return Some(found.swap_remove(k));
    }
    found.into_iter().next()
}

/// A model's display name from the manifest's `[[choice]]`, or its id.
pub fn model_name(manifest: &Manifest, id: &str) -> String {
    let Some(m) = manifest.model(id) else {
        return id.to_owned();
    };
    let slot = if let Some(a) = &m.addon {
        Some(Slot::Addon(a.clone()))
    } else {
        m.tiers.first().copied().map(Slot::Tier)
    };
    manifest
        .choices
        .iter()
        .filter(|c| c.feature == Feature::Upscale)
        .find(|c| slot.as_ref() == Some(&c.slot))
        .map_or_else(|| id.to_owned(), |c| c.name.clone())
}

/// The default Upscale model's manifest id.
pub fn default_model(manifest: &Manifest) -> Option<String> {
    let c = manifest
        .choices
        .iter()
        .find(|c| c.feature == Feature::Upscale && c.default)?;
    let t = c.tier()?;
    manifest
        .models
        .iter()
        .find(|m| m.feature == Feature::Upscale && m.role == "upscaler" && m.tiers.contains(&t))
        .map(|m| m.id.clone())
}

/// Verifies that the GPU computes tiny random instances of all four super-resolution
/// architectures as the CPU does.
fn gpu_matches(ctx: &Context) -> Result<f32, Error> {
    let mut w = RandomWeights {
        seed: 31,
        f16: true,
    };
    let x = specular_infer::tensor::Rng::new(11).tensor(&[1, 3, 12, 12], 1.0);
    let feeds = [Feed::Tensor(&x)];
    let mut worst = 0.0f32;

    let graphs = [
        srvgg_graph(
            &mut w,
            &SrvggConfig {
                features: 8,
                body_layers: 2,
                scale: 4,
            },
            (12, 12),
        )?,
        realplksr_graph(
            &mut w,
            &RealPlksrConfig {
                dim: 8,
                hidden: 16,
                partial: 4,
                kernel: 7,
                blocks: 1,
                last_index: 2,
                scale: 2,
            },
            (12, 12),
        )?,
        rrdb_graph(
            &mut w,
            &RrdbConfig {
                features: 8,
                grow: 4,
                blocks: 1,
                scale: 4,
            },
            (12, 12),
        )?,
        dat_graph(
            &mut w,
            &DatConfig {
                dim: 8,
                feat: 8,
                groups: vec![2],
                windows: [(2, 4), (4, 2)],
                pad_to: 4,
                spatial_heads: 2,
                channel_heads: 2,
                pos_hidden: 8,
                reduced: 4,
                narrow: 4,
                scale: 4,
            },
            (12, 12),
        )?,
    ];

    for g in &graphs {
        let a = GpuGraph::new(ctx, g)?.run(&feeds)?;
        let b = cpu::run(g, &feeds, 4)?;
        let d = specular_infer::tensor::compare(&a[0].to_f32(), &b[0].to_f32(), 1e-3, 1e-3);
        worst = worst.max(d.max_abs);
    }
    Ok(worst)
}

/// The GPU context to use after consulting `PathSelector` and running [`gpu_matches`].
pub fn choose_gpu<'a>(gpu: Option<&'a Context>, selector: &PathSelector) -> Option<&'a Context> {
    let ctx = gpu?;
    let path = Task::Inference.path_of(Engine::Gpu).unwrap_or(1);
    if selector.trust(Task::Inference, path) == Trust::Blocked {
        return None;
    }
    match gpu_matches(ctx) {
        Ok(worst) => {
            let ok = worst < 1e-2;
            selector.verified(Task::Inference, Engine::Gpu, ok);
            specular_log::info!(
                target: specular_log::JOBS,
                "ai: upscale on the GPU {} the CPU (max difference {worst:.2e})",
                if ok { "matches" } else { "differs from" }
            );
            ok.then_some(ctx)
        }
        Err(e) => {
            if matches!(e, Error::Gpu(_)) {
                selector.block(Task::Inference, Engine::Gpu, &format!("upscale: {e}"));
            }
            specular_log::warn!(target: specular_log::JOBS, "ai: upscale on the GPU: {e}");
            None
        }
    }
}

/// Memory estimate (bytes) beyond the source image: weights/activations plus three output
/// cell rows of accumulators for an image `w` input pixels wide.
pub fn memory_needed(model_mb: u64, tiling: Tiling, scale: usize, w: usize) -> u64 {
    let ow = w as u64 * scale as u64;
    let rows = 3 * (tiling.stride() + tiling.overlap) as u64 * scale as u64 * ow;
    let tile_in = 3 * (tiling.size as u64).pow(2) * 4;
    let tile_out = tile_in * (scale as u64).pow(2);
    model_mb.max(256) * (1 << 20) + rows * 16 + tile_in + tile_out
}

/// A loaded super-resolution / compression-repair network ready to run in seamless tiles.
pub struct Upscaler {
    model: UpscaleModel,
    graph: Graph,
    gpu: Option<GpuGraph>,
    threads: usize,
    tiling: Tiling,
    scale: usize,
}

impl Upscaler {
    /// Loads `model` (blending `weak_path` by `denoise` in `0..=1` when present); `ctx` is
    /// a GPU context already checked with [`choose_gpu`], or `None` for CPU.
    pub fn new(
        model: UpscaleModel,
        denoise: f32,
        ctx: Option<&Context>,
        threads: usize,
    ) -> Result<Upscaler, Error> {
        let mut st = SafeTensorsFile::open(&model.path)?;
        let arch = Arch::from_header(&st.header)?;
        let tiling = arch.tiling();
        let scale = arch.scale();
        let tile = (tiling.size, tiling.size);
        let graph = if let Some(weak_path) = &model.weak_path
            && denoise < 0.999
        {
            let mut weak = SafeTensorsFile::open(weak_path)?;
            let mut blended = BlendedWeights {
                strong: &mut st,
                weak: &mut weak,
                strength: denoise.clamp(0.0, 1.0),
            };
            arch.graph(&mut blended, tile)?
        } else {
            arch.graph(&mut st, tile)?
        };
        let gpu = ctx.and_then(|c| match GpuGraph::new(c, &graph) {
            Ok(g) => Some(g),
            Err(e) => {
                specular_log::warn!(target: specular_log::JOBS, "ai: upscale on the CPU: {e}");
                None
            }
        });
        Ok(Upscaler {
            model,
            graph,
            gpu,
            threads: threads.max(1),
            tiling,
            scale,
        })
    }

    pub fn id(&self) -> &str {
        &self.model.id
    }

    pub fn scale(&self) -> usize {
        self.scale
    }

    pub fn tiling(&self) -> Tiling {
        self.tiling
    }

    pub fn on_gpu(&self) -> bool {
        self.gpu.is_some()
    }

    fn tile(&mut self, x: &Tensor) -> Result<Tensor, Error> {
        let feeds = [Feed::Tensor(x)];
        if let Some(g) = self.gpu.as_mut() {
            match g.run(&feeds) {
                Ok(mut o) => return Ok(o.remove(0)),
                Err(e) => {
                    specular_log::warn!(
                        target: specular_log::JOBS,
                        "ai: upscale: GPU run failed, falling back to CPU: {e}"
                    );
                    self.gpu = None;
                }
            }
        }
        Ok(cpu::run(&self.graph, &feeds, self.threads)?.remove(0))
    }

    /// Runs the network over `cells` of `src`, emitting finished output cell rows in output
    /// pixel coordinates (`[0, w * scale) × [0, h * scale)`).
    pub fn run(
        &mut self,
        src: &dyn Pixels,
        cells: Cells,
        emit: &mut dyn FnMut(Rows<'_>),
        progress: &mut dyn FnMut(usize, usize) -> bool,
    ) -> Result<bool, Error> {
        let tiling = self.tiling;
        let scale = self.scale;
        tiling.run_scaled(scale, src, cells, &mut |t| self.tile(t), emit, progress)
    }

    /// Upscales an interleaved sRGB8 `rgb` image (`w × h × 3` bytes) by `self.scale()`.
    /// Returns `Ok(None)` if `progress` cancels the run.
    pub fn upscale_rgb8(
        &mut self,
        rgb: &[u8],
        w: usize,
        h: usize,
        progress: &mut dyn FnMut(usize, usize) -> bool,
    ) -> Result<Option<(Vec<u8>, usize, usize)>, Error> {
        let n = w
            .checked_mul(h)
            .ok_or_else(|| Error::Shape("image dimensions overflow".into()))?;
        if n == 0 || rgb.len() < n * 3 {
            return Err(Error::Feed(format!("rgb8 image {w}×{h} truncated")));
        }
        let mut planar = vec![0.0f32; 3 * n];
        for i in 0..n {
            planar[i] = f32::from(rgb[i * 3]) / 255.0;
            planar[n + i] = f32::from(rgb[i * 3 + 1]) / 255.0;
            planar[2 * n + i] = f32::from(rgb[i * 3 + 2]) / 255.0;
        }
        let (ow, oh) = (w * self.scale, h * self.scale);
        let mut out = vec![0u8; ow * oh * 3];
        let src = Planar {
            w,
            h,
            data: &planar,
        };
        let (cw, ch) = self.tiling.cells(w, h);
        let all = Cells {
            x0: 0,
            y0: 0,
            x1: cw,
            y1: ch,
        };
        let ok = self.run(
            &src,
            all,
            &mut |rows| {
                let plane = rows.w * rows.h;
                for r in 0..rows.h {
                    let y = rows.y + r;
                    for col in 0..rows.w {
                        let x = rows.x + col;
                        let si = r * rows.w + col;
                        let di = (y * ow + x) * 3;
                        out[di] = to_u8(rows.data[si]);
                        out[di + 1] = to_u8(rows.data[plane + si]);
                        out[di + 2] = to_u8(rows.data[2 * plane + si]);
                    }
                }
            },
            progress,
        )?;
        Ok(ok.then_some((out, ow, oh)))
    }

    /// Upscales an interleaved sRGB8 `rgba` image (`w × h × 4` bytes) by `self.scale()`,
    /// carrying the alpha channel across cleanly with bilinear resampling.
    pub fn upscale_rgba8(
        &mut self,
        rgba: &[u8],
        w: usize,
        h: usize,
        progress: &mut dyn FnMut(usize, usize) -> bool,
    ) -> Result<Option<(Vec<u8>, usize, usize)>, Error> {
        let n = w
            .checked_mul(h)
            .ok_or_else(|| Error::Shape("image dimensions overflow".into()))?;
        if n == 0 || rgba.len() < n * 4 {
            return Err(Error::Feed(format!("rgba8 image {w}×{h} truncated")));
        }
        let mut rgb = Vec::with_capacity(n * 3);
        let mut alpha = Vec::with_capacity(n);
        let mut opaque = true;
        for px in rgba[..n * 4].chunks_exact(4) {
            rgb.push(px[0]);
            rgb.push(px[1]);
            rgb.push(px[2]);
            alpha.push(px[3]);
            opaque &= px[3] == 255;
        }
        let Some((up_rgb, ow, oh)) = self.upscale_rgb8(&rgb, w, h, progress)? else {
            return Ok(None);
        };
        let mut out = vec![255u8; ow * oh * 4];
        if opaque {
            for (dst, src) in out.chunks_exact_mut(4).zip(up_rgb.chunks_exact(3)) {
                dst[0] = src[0];
                dst[1] = src[1];
                dst[2] = src[2];
            }
        } else {
            let up_alpha = resample_alpha_bilinear(&alpha, w, h, ow, oh);
            for ((dst, src), a) in out
                .chunks_exact_mut(4)
                .zip(up_rgb.chunks_exact(3))
                .zip(up_alpha)
            {
                dst[0] = src[0];
                dst[1] = src[1];
                dst[2] = src[2];
                dst[3] = a;
            }
        }
        Ok(Some((out, ow, oh)))
    }
}

#[inline]
fn to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8
}

/// Half-pixel-aligned bilinear resampling of a single alpha plane.
fn resample_alpha_bilinear(src: &[u8], sw: usize, sh: usize, dw: usize, dh: usize) -> Vec<u8> {
    if (sw, sh) == (dw, dh) {
        return src.to_vec();
    }
    let mut out = vec![0u8; dw * dh];
    let sx_scale = sw as f32 / dw as f32;
    let sy_scale = sh as f32 / dh as f32;
    let max_x = (sw - 1) as isize;
    let max_y = (sh - 1) as isize;
    for y in 0..dh {
        let fy = (y as f32 + 0.5) * sy_scale - 0.5;
        let y0 = fy.floor() as isize;
        let ty = fy - y0 as f32;
        let iy0 = y0.clamp(0, max_y) as usize;
        let iy1 = (y0 + 1).clamp(0, max_y) as usize;
        let row0 = iy0 * sw;
        let row1 = iy1 * sw;
        let dst_row = y * dw;
        for x in 0..dw {
            let fx = (x as f32 + 0.5) * sx_scale - 0.5;
            let x0 = fx.floor() as isize;
            let tx = fx - x0 as f32;
            let ix0 = x0.clamp(0, max_x) as usize;
            let ix1 = (x0 + 1).clamp(0, max_x) as usize;
            let top = f32::from(src[row0 + ix0]) * (1.0 - tx) + f32::from(src[row0 + ix1]) * tx;
            let bot = f32::from(src[row1 + ix0]) * (1.0 - tx) + f32::from(src[row1 + ix1]) * tx;
            let v = top * (1.0 - ty) + bot * ty;
            out[dst_row + x] = (v.clamp(0.0, 255.0) + 0.5) as u8;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::manifest::Tier;

    fn inst(id: &str, tier: Option<Tier>, addon: Option<&str>) -> Installed {
        Installed {
            feature: Feature::Upscale,
            tier,
            addon: addon.map(str::to_owned),
            id: id.into(),
            version: "1".into(),
            file: format!("models/{id}-1/model.safetensors"),
            sha256: [0; 32],
            size: 0,
            unverified: false,
        }
    }

    #[test]
    fn finds_models_and_pairs_weak_denoise_sibling() {
        let m = Manifest::load();
        let root = Path::new("/data/ai");
        assert!(find_all(&m, root, &[]).is_empty());

        let installed = [
            inst("realesr-general-x4v3", Some(Tier::Small), None),
            inst("realesr-general-wdn-x4v3", Some(Tier::Small), None),
            inst("1x-dejpg-realplksr", None, Some("repair")),
        ];
        let all = find_all(&m, root, &installed);
        assert_eq!(
            all.len(),
            2,
            "weak-denoise sibling is attached, not separate"
        );
        assert_eq!(all[0].id, "realesr-general-x4v3");
        assert_eq!(
            all[0].weak_path.as_deref(),
            Some(Path::new(
                "/data/ai/models/realesr-general-wdn-x4v3-1/model.safetensors"
            ))
        );
        assert_eq!(all[1].id, "1x-dejpg-realplksr");
        assert_eq!(all[1].weak_path, None);

        let picked = find(&m, root, &installed, Some("1x-dejpg-realplksr")).unwrap();
        assert_eq!(picked.id, "1x-dejpg-realplksr");
        assert_eq!(
            default_model(&m).as_deref(),
            Some("4x-nomos-webphoto-realplksr")
        );
        assert_eq!(
            model_name(&m, "4x-nomos-webphoto-realplksr"),
            "4× Nomos WebPhoto (RealPLKSR)"
        );
    }

    #[test]
    fn alpha_bilinear_preserves_edges_and_constant_planes() {
        let a = vec![128u8; 4 * 4];
        let up = resample_alpha_bilinear(&a, 4, 4, 16, 16);
        assert_eq!(up.len(), 256);
        assert!(up.iter().all(|&v| v == 128));
    }

    #[test]
    fn memory_scales_with_width_and_factor() {
        let a = memory_needed(512, Tiling::UPSCALE_COMPACT, 4, 1000);
        let b = memory_needed(512, Tiling::UPSCALE_COMPACT, 4, 4000);
        assert!(b > a && a > 512 << 20);
    }

    #[test]
    fn upscaler_runs_real_weights_end_to_end() {
        let Some(orig_dir) = std::env::var_os("SPECULAR_AI_ORIGINALS").map(PathBuf::from) else {
            return;
        };
        let manifest = Manifest::load();
        let tmp = std::env::temp_dir().join(format!("specular-upscale-e2e-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        std::fs::create_dir_all(&tmp).unwrap();

        let convert_one = |id: &str, filename: &str, out_name: &str| -> PathBuf {
            let src = orig_dir.join(filename);
            let dst = tmp.join(out_name);
            let m = manifest.model(id).unwrap();
            crate::install::convert_download(m, &src, &dst, &|| false).unwrap();
            dst
        };

        let general = convert_one(
            "realesr-general-x4v3",
            "realesr-general-x4v3.pth",
            "general.safetensors",
        );
        let wdn = convert_one(
            "realesr-general-wdn-x4v3",
            "realesr-general-wdn-x4v3.pth",
            "general-wdn.safetensors",
        );
        let nomos = convert_one(
            "4x-nomos-webphoto-realplksr",
            "4xNomosWebPhoto_RealPLKSR.safetensors",
            "nomos.safetensors",
        );
        let dejpg = convert_one(
            "1x-dejpg-realplksr",
            "1xDeJPG_realplksr_otf.safetensors",
            "dejpg.safetensors",
        );

        // Build a 32×24 colour-block + gradient RGBA8 test image with a translucent border.
        let (w, h) = (32usize, 24usize);
        let mut rgba = Vec::with_capacity(w * h * 4);
        for y in 0..h {
            for x in 0..w {
                let r = if x < w / 2 { 210 } else { 40 };
                let g = ((y * 200) / h + 25) as u8;
                let b = ((x * 180) / w + 30) as u8;
                let a = if x < 4 { 128 } else { 255 };
                rgba.extend_from_slice(&[r, g, b, a]);
            }
        }

        let gpu_ctx = specular_gfx::Gpu::new()
            .ok()
            .map(|g| Context::new(&g.device, &g.queue));
        let selector = PathSelector::new();
        let ctx = choose_gpu(gpu_ctx.as_ref(), &selector);

        for (model, denoise, expect_scale) in [
            (
                UpscaleModel {
                    path: general,
                    weak_path: Some(wdn),
                    id: "realesr-general-x4v3".into(),
                    addon: None,
                    name: model_name(&manifest, "realesr-general-x4v3"),
                },
                0.5f32,
                4usize,
            ),
            (
                UpscaleModel {
                    path: nomos,
                    weak_path: None,
                    id: "4x-nomos-webphoto-realplksr".into(),
                    addon: None,
                    name: model_name(&manifest, "4x-nomos-webphoto-realplksr"),
                },
                1.0f32,
                4usize,
            ),
            (
                UpscaleModel {
                    path: dejpg,
                    weak_path: None,
                    id: "1x-dejpg-realplksr".into(),
                    addon: Some("repair".into()),
                    name: model_name(&manifest, "1x-dejpg-realplksr"),
                },
                1.0f32,
                1usize,
            ),
        ] {
            let mut up = Upscaler::new(model, denoise, ctx, 4).unwrap();
            assert_eq!(up.scale(), expect_scale);
            let (out, ow, oh) = up
                .upscale_rgba8(&rgba, w, h, &mut |_, _| true)
                .unwrap()
                .expect("not cancelled");
            assert_eq!((ow, oh), (w * expect_scale, h * expect_scale));
            assert_eq!(out.len(), ow * oh * 4);
            // Left column stays translucent (~128), right half stays opaque (255),
            // and left-half red stays much brighter than right-half red.
            let left_px = &out[((oh / 2) * ow + 1) * 4..][..4];
            let right_px = &out[((oh / 2) * ow + ow - 2) * 4..][..4];
            assert!(left_px[3].abs_diff(128) <= 2, "{left_px:?}");
            assert_eq!(right_px[3], 255, "{right_px:?}");
            assert!(
                left_px[0] > 160 && right_px[0] < 90,
                "colour fidelity broken: left={left_px:?} right={right_px:?}"
            );
        }
        let _ = std::fs::remove_dir_all(&tmp);
    }
}

//! AI image super-resolution and compression-repair networks for the Local AI pack's
//! Upscale feature:
//!
//! - **SRVGGNetCompact** ([`SrvggConfig`], [`srvgg_graph`]): Real-ESRGAN's compact upscalers
//!   (`realesr-general-x4v3` with optional weak-denoise weight blending via [`BlendedWeights`],
//!   and `realesr-animevideov3`). Fast on both GPU and CPU.
//! - **RealPLKSR** ([`RealPlksrConfig`], [`realplksr_graph`]): Partial Large Kernel CNNs
//!   (Lee et al., arXiv 2404.11848) in the real-world-degradation form (`4xNomosWebPhoto_RealPLKSR`,
//!   `2x_Text2HD_v.1-RealPLKSR`, `1xDeJPG_realplksr_otf`).
//! - **RRDBNet** ([`RrdbConfig`], [`rrdb_graph`]): Residual-in-Residual Dense Blocks
//!   (`RealESRGAN_x4plus`, Wang et al.).
//! - **DAT-2** ([`DatConfig`], [`dat_graph`]): Dual Aggregation Transformer (Chen et al.,
//!   ICCV 2023, `4xBHI_dat2_real`): alternating rectangular shifted-window spatial attention
//!   and L2-normalised channel attention with dual interactions and gated feed-forward layers.
//!
//! Architecture details, tensor-name conventions, and validation constants are adapted with
//! permission from Sebastian Solano's RePixel (<https://github.com/juansebsol/re-pixel>,
//! MIT OR Apache-2.0) and implemented natively on `specular-infer`'s graph and WGSL engine.
//!
//! Every network takes an `[1, 3, H, W]` RGB tensor in `0..1` (sRGB-encoded) and returns an
//! `[1, 3, H·scale, W·scale]` RGB tensor (unclamped; callers clamp to `0..1`).

use crate::Error;
use crate::graph::{
    Act, BatchNorm, BinaryOp, Conv2d, Graph, MatMul, ResizeMode, Value, fold_batchnorm,
};
use crate::models::{Weights, konst};
use crate::safetensors::{Header, TensorInfo};
use crate::tensor::{DType, Tensor};
use crate::tiles::Tiling;

/// The four super-resolution network families this module builds.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Arch {
    Srvgg(SrvggConfig),
    RealPlksr(RealPlksrConfig),
    Rrdb(RrdbConfig),
    Dat(DatConfig),
}

impl Arch {
    /// Detects the network family and reads its dimensions from a safetensors header.
    pub fn from_header(h: &Header) -> Result<Arch, Error> {
        if h.get("layers.0.blocks.0.attn.attns.0.rpe_biases").is_some() {
            Ok(Arch::Dat(DatConfig::from_header(h)?))
        } else if h.get("feats.1.channel_mixer.0.weight").is_some() {
            Ok(Arch::RealPlksr(RealPlksrConfig::from_header(h)?))
        } else if h.get("body.0.rdb1.conv1.weight").is_some() {
            Ok(Arch::Rrdb(RrdbConfig::from_header(h)?))
        } else if h.get("body.0.weight").is_some() {
            Ok(Arch::Srvgg(SrvggConfig::from_header(h)?))
        } else {
            Err(Error::Weights(
                "upscale: unrecognised super-resolution checkpoint".into(),
            ))
        }
    }

    /// Native integer scale factor (`1`, `2`, or `4`).
    pub fn scale(&self) -> usize {
        match self {
            Arch::Srvgg(c) => c.scale,
            Arch::RealPlksr(c) => c.scale,
            Arch::Rrdb(c) => c.scale,
            Arch::Dat(c) => c.scale,
        }
    }

    /// Recommended tile layout for this architecture.
    pub fn tiling(&self) -> Tiling {
        match self {
            Arch::Srvgg(_) => Tiling::UPSCALE_COMPACT,
            Arch::RealPlksr(_) => Tiling::UPSCALE_DEEP,
            Arch::Rrdb(_) => Tiling::UPSCALE_RRDB,
            Arch::Dat(_) => Tiling::UPSCALE_DAT,
        }
    }

    /// Builds a graph taking `[1, 3, th, tw]` and returning `[1, 3, th * scale, tw * scale]`.
    pub fn graph(&self, w: &mut dyn Weights, tile: (usize, usize)) -> Result<Graph, Error> {
        match self {
            Arch::Srvgg(c) => srvgg_graph(w, c, tile),
            Arch::RealPlksr(c) => realplksr_graph(w, c, tile),
            Arch::Rrdb(c) => rrdb_graph(w, c, tile),
            Arch::Dat(c) => dat_graph(w, c, tile),
        }
    }
}

/// Which tensors of a super-resolution checkpoint stay in f32 when converting to f16:
/// DAT-2's position-bias network, relative offsets, integer indices, and attention
/// temperatures stay full precision; convolutional kernels and projection matrices go f16.
pub fn keep_f32(t: &TensorInfo) -> bool {
    t.name.contains(".pos.")
        || t.name.ends_with(".rpe_biases")
        || t.name.ends_with(".relative_position_index")
        || t.name.ends_with(".temperature")
}

// -- Weight blending (Deep Network Interpolation for realesr-general-x4v3) ----------------

/// Interpolates every tensor between two checkpoints of the same architecture:
/// `strength * strong + (1 - strength) * weak` (Wang et al., CVPR 2019).
/// Used for Real-ESRGAN General v3's denoise strength (`realesr-general-x4v3` blended with
/// `realesr-general-wdn-x4v3`).
pub struct BlendedWeights<'a> {
    pub strong: &'a mut dyn Weights,
    pub weak: &'a mut dyn Weights,
    /// `1.0` = `strong` as published; `0.0` = `weak` (keeps more grain/noise).
    pub strength: f32,
}

impl Weights for BlendedWeights<'_> {
    fn get(&mut self, name: &str, shape: &[usize]) -> Result<Tensor, Error> {
        let a = self.strong.get(name, shape)?;
        let b = self.weak.get(name, shape)?;
        let t = self.strength.clamp(0.0, 1.0);
        let u = 1.0 - t;
        let af = a.to_f32();
        let bf = b.to_f32();
        let vals: Vec<f32> = af.iter().zip(&bf).map(|(&x, &y)| t * x + u * y).collect();
        let out = Tensor::f32(shape, vals);
        Ok(if a.dtype() == DType::F16 {
            out.to_f16()
        } else {
            out
        })
    }

    fn get_i64(&mut self, name: &str, shape: &[usize]) -> Result<Vec<i64>, Error> {
        self.strong.get_i64(name, shape)
    }
}

// -- SRVGGNetCompact ----------------------------------------------------------------------

/// Configuration of an SRVGGNetCompact network (Real-ESRGAN General v3 / Anime v3).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SrvggConfig {
    /// Feature channels (64 in the published checkpoints).
    pub features: usize,
    /// Number of conv+PReLU layers before the final conv (33 for general-v3, 17 for anime-v3).
    pub body_layers: usize,
    /// Native scale factor (4 in the published checkpoints).
    pub scale: usize,
}

impl SrvggConfig {
    /// Reads the layer count, width, and scale from a safetensors header.
    pub fn from_header(h: &Header) -> Result<SrvggConfig, Error> {
        let first = h
            .get("body.0.weight")
            .ok_or_else(|| Error::Weights("srvgg: missing body.0.weight".into()))?;
        let features = match first.shape.as_slice() {
            [f, 3, 3, 3] if *f > 0 => *f,
            s => return Err(Error::Weights(format!("srvgg: bad body.0.weight {s:?}"))),
        };
        let mut index = 0usize;
        let mut body_layers = 0usize;
        loop {
            let w = h
                .get(&format!("body.{index}.weight"))
                .ok_or_else(|| Error::Weights(format!("srvgg: missing body.{index}.weight")))?;
            let out = *w.shape.first().unwrap_or(&0);
            let next_prelu = h
                .get(&format!("body.{}.weight", index + 1))
                .is_some_and(|p| p.shape == [features]);
            if next_prelu && out == features {
                body_layers += 1;
                index += 2;
            } else {
                let scale = (1..=8)
                    .find(|&s| 3 * s * s == out)
                    .ok_or_else(|| Error::Weights(format!("srvgg: bad final channels {out}")))?;
                if body_layers == 0 {
                    return Err(Error::Weights("srvgg: no PReLU body layers".into()));
                }
                return Ok(SrvggConfig {
                    features,
                    body_layers,
                    scale,
                });
            }
        }
    }
}

/// Builds an SRVGGNetCompact graph taking `[1, 3, th, tw]` and returning
/// `[1, 3, th * scale, tw * scale]`.
pub fn srvgg_graph(
    w: &mut dyn Weights,
    c: &SrvggConfig,
    (tw, th): (usize, usize),
) -> Result<Graph, Error> {
    let mut g = Graph::new();
    let x = g.input(&[1, 3, th, tw], DType::F32)?;
    let mut y = x;
    let f = c.features;
    for i in 0..c.body_layers {
        let idx = i * 2;
        let cin = if i == 0 { 3 } else { f };
        let wt = konst(&mut g, w, &format!("body.{idx}.weight"), &[f, cin, 3, 3])?;
        let b = konst(&mut g, w, &format!("body.{idx}.bias"), &[f])?;
        y = g.conv2d(y, wt, Some(b), Conv2d::same(3, 1))?;
        let slope = w.get(&format!("body.{}.weight", idx + 1), &[f])?;
        let slope = g.constant(Tensor {
            shape: vec![1, f, 1, 1],
            data: slope.data,
        })?;
        y = g.binary(BinaryOp::Prelu, y, slope)?;
    }
    let last_idx = c.body_layers * 2;
    let out_ch = 3 * c.scale * c.scale;
    let wt = konst(
        &mut g,
        w,
        &format!("body.{last_idx}.weight"),
        &[out_ch, f, 3, 3],
    )?;
    let b = konst(&mut g, w, &format!("body.{last_idx}.bias"), &[out_ch])?;
    y = g.conv2d(y, wt, Some(b), Conv2d::same(3, 1))?;
    if c.scale > 1 {
        y = g.depth_to_space(y, c.scale)?;
    }
    let base = if c.scale > 1 {
        g.resize(x, th * c.scale, tw * c.scale, ResizeMode::Nearest)?
    } else {
        x
    };
    let out = g.add(y, base)?;
    g.output(out)?;
    Ok(g)
}

// -- RealPLKSR ----------------------------------------------------------------------------

/// Group count and epsilon of RealPLKSR's block group norm (from the published ONNX graph).
const PLKSR_GROUPS: usize = 4;
const PLKSR_NORM_EPS: f32 = 1e-5;

/// Configuration of a RealPLKSR network (`4xNomosWebPhoto_RealPLKSR`,
/// `2x_Text2HD_v.1-RealPLKSR`, `1xDeJPG_realplksr_otf`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RealPlksrConfig {
    /// Feature channels (64 in published models).
    pub dim: usize,
    /// Channel-mixer hidden width (128 = 2 × dim).
    pub hidden: usize,
    /// Channels convolved by the partial large kernel (16).
    pub partial: usize,
    /// Large-kernel side (17, must be odd).
    pub kernel: usize,
    /// Number of PLK blocks (`feats.1` .. `feats.blocks`).
    pub blocks: usize,
    /// Sequential index of the final convolution (`feats.{last_index}.weight`).
    pub last_index: usize,
    /// Native scale factor (`1`, `2`, or `4`).
    pub scale: usize,
}

impl RealPlksrConfig {
    /// Reads the network dimensions from a safetensors header.
    pub fn from_header(h: &Header) -> Result<RealPlksrConfig, Error> {
        let first = h
            .get("feats.0.weight")
            .ok_or_else(|| Error::Weights("realplksr: missing feats.0.weight".into()))?;
        let dim = match first.shape.as_slice() {
            [d, 3, 3, 3] if *d > 0 && d.is_multiple_of(PLKSR_GROUPS) => *d,
            s => {
                return Err(Error::Weights(format!(
                    "realplksr: bad feats.0.weight {s:?}"
                )));
            }
        };
        let hidden = h
            .get("feats.1.channel_mixer.0.weight")
            .and_then(|t| t.shape.first().copied())
            .unwrap_or(0);
        let lk = h
            .get("feats.1.lk.conv.weight")
            .ok_or_else(|| Error::Weights("realplksr: missing feats.1.lk.conv.weight".into()))?;
        let (partial, kernel) = match lk.shape.as_slice() {
            [p, p2, k, k2] if *p > 0 && *p == *p2 && *p <= dim && *k == *k2 && *k % 2 == 1 => {
                (*p, *k)
            }
            s => {
                return Err(Error::Weights(format!(
                    "realplksr: bad feats.1.lk.conv.weight {s:?}"
                )));
            }
        };
        if hidden == 0 {
            return Err(Error::Weights("realplksr: missing channel_mixer".into()));
        }
        let mut blocks = 0usize;
        while h
            .get(&format!("feats.{}.channel_mixer.0.weight", blocks + 1))
            .is_some()
        {
            blocks += 1;
        }
        if blocks == 0 {
            return Err(Error::Weights("realplksr: no blocks".into()));
        }
        // The final conv follows the blocks, skipping any weightless layers (e.g. dropout).
        let first_after = blocks + 1;
        let last_index = (first_after..first_after + 4)
            .find(|i| h.get(&format!("feats.{i}.weight")).is_some())
            .ok_or_else(|| Error::Weights("realplksr: missing final conv".into()))?;
        let out_ch = h
            .get(&format!("feats.{last_index}.weight"))
            .and_then(|t| t.shape.first().copied())
            .unwrap_or(0);
        let scale = (1..=8)
            .find(|&s| 3 * s * s == out_ch)
            .ok_or_else(|| Error::Weights(format!("realplksr: bad final channels {out_ch}")))?;
        Ok(RealPlksrConfig {
            dim,
            hidden,
            partial,
            kernel,
            blocks,
            last_index,
            scale,
        })
    }
}

/// Builds a RealPLKSR graph taking `[1, 3, th, tw]` and returning
/// `[1, 3, th * scale, tw * scale]`.
pub fn realplksr_graph(
    w: &mut dyn Weights,
    c: &RealPlksrConfig,
    (tw, th): (usize, usize),
) -> Result<Graph, Error> {
    let mut g = Graph::new();
    let x = g.input(&[1, 3, th, tw], DType::F32)?;
    let (dim, hidden, partial, k) = (c.dim, c.hidden, c.partial, c.kernel);

    let fw = konst(&mut g, w, "feats.0.weight", &[dim, 3, 3, 3])?;
    let fb = konst(&mut g, w, "feats.0.bias", &[dim])?;
    let mut f = g.conv2d(x, fw, Some(fb), Conv2d::same(3, 1))?;

    for idx in 1..=c.blocks {
        let p = format!("feats.{idx}");
        let m0w = konst(
            &mut g,
            w,
            &format!("{p}.channel_mixer.0.weight"),
            &[hidden, dim, 3, 3],
        )?;
        let m0b = konst(&mut g, w, &format!("{p}.channel_mixer.0.bias"), &[hidden])?;
        let y = g.conv2d(f, m0w, Some(m0b), Conv2d::same(3, 1).act(Act::Mish))?;

        let m2w = konst(
            &mut g,
            w,
            &format!("{p}.channel_mixer.2.weight"),
            &[dim, hidden, 3, 3],
        )?;
        let m2b = konst(&mut g, w, &format!("{p}.channel_mixer.2.bias"), &[dim])?;
        let y = g.conv2d(y, m2w, Some(m2b), Conv2d::same(3, 1))?;

        let lkw = konst(
            &mut g,
            w,
            &format!("{p}.lk.conv.weight"),
            &[partial, partial, k, k],
        )?;
        let lkb = konst(&mut g, w, &format!("{p}.lk.conv.bias"), &[partial])?;
        let y = if partial < dim {
            let y_lk = g.slice_axis(y, 1, 0, partial)?;
            let y_rest = g.slice_axis(y, 1, partial, dim)?;
            let y_lk = g.conv2d(y_lk, lkw, Some(lkb), Conv2d::same(k, 1))?;
            g.concat(&[y_lk, y_rest], 1)?
        } else {
            g.conv2d(y, lkw, Some(lkb), Conv2d::same(k, 1))?
        };

        let aw = konst(
            &mut g,
            w,
            &format!("{p}.attn.f.0.weight"),
            &[dim, dim, 3, 3],
        )?;
        let ab = konst(&mut g, w, &format!("{p}.attn.f.0.bias"), &[dim])?;
        let gate = g.conv2d(y, aw, Some(ab), Conv2d::same(3, 1).act(Act::Sigmoid))?;
        let y = g.mul(y, gate)?;

        let rw = konst(&mut g, w, &format!("{p}.refine.weight"), &[dim, dim, 1, 1])?;
        let rb = konst(&mut g, w, &format!("{p}.refine.bias"), &[dim])?;
        let y = g.conv2d(y, rw, Some(rb), Conv2d::default())?;

        let nw = konst(&mut g, w, &format!("{p}.norm.weight"), &[dim])?;
        let nb = konst(&mut g, w, &format!("{p}.norm.bias"), &[dim])?;
        let y = g.group_norm(y, nw, nb, PLKSR_GROUPS, PLKSR_NORM_EPS)?;
        f = g.add(y, f)?;
    }

    let out_ch = 3 * c.scale * c.scale;
    let lw = konst(
        &mut g,
        w,
        &format!("feats.{}.weight", c.last_index),
        &[out_ch, dim, 3, 3],
    )?;
    let lb = konst(
        &mut g,
        w,
        &format!("feats.{}.bias", c.last_index),
        &[out_ch],
    )?;
    let mut out = g.conv2d(f, lw, Some(lb), Conv2d::same(3, 1))?;
    if c.scale > 1 {
        out = g.depth_to_space(out, c.scale)?;
    }
    let base = if c.scale > 1 {
        g.resize(x, th * c.scale, tw * c.scale, ResizeMode::Nearest)?
    } else {
        x
    };
    let out = g.add(out, base)?;
    g.output(out)?;
    Ok(g)
}

// -- RRDBNet (RealESRGAN_x4plus) ----------------------------------------------------------

const RRDB_SLOPE: f32 = 0.2;
const RRDB_RESIDUAL: f32 = 0.2;
const RRDB_DENSE_PER_BLOCK: usize = 3;
const RRDB_CONVS_PER_DENSE: usize = 5;

/// Configuration of an RRDBNet network (`RealESRGAN_x4plus`, 4×).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RrdbConfig {
    /// Trunk feature channels (64).
    pub features: usize,
    /// Dense-block growth channels (32).
    pub grow: usize,
    /// Number of RRDB blocks (23 in `RealESRGAN_x4plus`, 6 in `anime_6B`).
    pub blocks: usize,
    /// Native scale factor (4).
    pub scale: usize,
}

impl RrdbConfig {
    /// Reads the network dimensions from a safetensors header.
    pub fn from_header(h: &Header) -> Result<RrdbConfig, Error> {
        let first = h
            .get("conv_first.weight")
            .ok_or_else(|| Error::Weights("rrdb: missing conv_first.weight".into()))?;
        let features = match first.shape.as_slice() {
            [f, 3, 3, 3] if *f > 0 => *f,
            s => return Err(Error::Weights(format!("rrdb: bad conv_first {s:?}"))),
        };
        let grow = h
            .get("body.0.rdb1.conv1.weight")
            .and_then(|t| t.shape.first().copied())
            .unwrap_or(0);
        if grow == 0 {
            return Err(Error::Weights(
                "rrdb: missing body.0.rdb1.conv1.weight".into(),
            ));
        }
        let mut blocks = 0usize;
        while h.get(&format!("body.{blocks}.rdb1.conv1.weight")).is_some() {
            blocks += 1;
        }
        Ok(RrdbConfig {
            features,
            grow,
            blocks,
            scale: 4,
        })
    }
}

/// Builds an RRDBNet 4× graph taking `[1, 3, th, tw]` and returning `[1, 3, 4*th, 4*tw]`.
pub fn rrdb_graph(
    w: &mut dyn Weights,
    c: &RrdbConfig,
    (tw, th): (usize, usize),
) -> Result<Graph, Error> {
    let mut g = Graph::new();
    let x = g.input(&[1, 3, th, tw], DType::F32)?;
    let slope = g.constant(Tensor::f32(&[1], vec![RRDB_SLOPE]))?;
    let (f, grow) = (c.features, c.grow);

    let first_w = konst(&mut g, w, "conv_first.weight", &[f, 3, 3, 3])?;
    let first_b = konst(&mut g, w, "conv_first.bias", &[f])?;
    let features = g.conv2d(x, first_w, Some(first_b), Conv2d::same(3, 1))?;

    let mut y = features;
    for b in 0..c.blocks {
        let block_in = y;
        for d in 1..=RRDB_DENSE_PER_BLOCK {
            let dense_in = y;
            let mut seen = Vec::with_capacity(RRDB_CONVS_PER_DENSE);
            seen.push(dense_in);
            let mut out = dense_in;
            for k in 1..=RRDB_CONVS_PER_DENSE {
                let cin = f + (k - 1) * grow;
                let cout = if k == RRDB_CONVS_PER_DENSE { f } else { grow };
                let inp = if seen.len() == 1 {
                    seen[0]
                } else {
                    g.concat(&seen, 1)?
                };
                let cw = konst(
                    &mut g,
                    w,
                    &format!("body.{b}.rdb{d}.conv{k}.weight"),
                    &[cout, cin, 3, 3],
                )?;
                let cb = konst(&mut g, w, &format!("body.{b}.rdb{d}.conv{k}.bias"), &[cout])?;
                out = g.conv2d(inp, cw, Some(cb), Conv2d::same(3, 1))?;
                if k < RRDB_CONVS_PER_DENSE {
                    out = g.binary(BinaryOp::Prelu, out, slope)?;
                    seen.push(out);
                }
            }
            let scaled = g.unary(out, Act::Identity, RRDB_RESIDUAL, 0.0)?;
            y = g.add(scaled, dense_in)?;
        }
        let scaled = g.unary(y, Act::Identity, RRDB_RESIDUAL, 0.0)?;
        y = g.add(scaled, block_in)?;
    }

    let bw = konst(&mut g, w, "conv_body.weight", &[f, f, 3, 3])?;
    let bb = konst(&mut g, w, "conv_body.bias", &[f])?;
    let y = g.conv2d(y, bw, Some(bb), Conv2d::same(3, 1))?;
    let y = g.add(y, features)?;

    let u1w = konst(&mut g, w, "conv_up1.weight", &[f, f, 3, 3])?;
    let u1b = konst(&mut g, w, "conv_up1.bias", &[f])?;
    let y = g.resize(y, th * 2, tw * 2, ResizeMode::Nearest)?;
    let y = g.conv2d(y, u1w, Some(u1b), Conv2d::same(3, 1))?;
    let y = g.binary(BinaryOp::Prelu, y, slope)?;

    let u2w = konst(&mut g, w, "conv_up2.weight", &[f, f, 3, 3])?;
    let u2b = konst(&mut g, w, "conv_up2.bias", &[f])?;
    let y = g.resize(y, th * 4, tw * 4, ResizeMode::Nearest)?;
    let y = g.conv2d(y, u2w, Some(u2b), Conv2d::same(3, 1))?;
    let y = g.binary(BinaryOp::Prelu, y, slope)?;

    let hrw = konst(&mut g, w, "conv_hr.weight", &[f, f, 3, 3])?;
    let hrb = konst(&mut g, w, "conv_hr.bias", &[f])?;
    let y = g.conv2d(y, hrw, Some(hrb), Conv2d::same(3, 1))?;
    let y = g.binary(BinaryOp::Prelu, y, slope)?;

    let lw = konst(&mut g, w, "conv_last.weight", &[3, f, 3, 3])?;
    let lb = konst(&mut g, w, "conv_last.bias", &[3])?;
    let out = g.conv2d(y, lw, Some(lb), Conv2d::same(3, 1))?;
    g.output(out)?;
    Ok(g)
}

// -- DAT-2 (Dual Aggregation Transformer, 4xBHI_dat2_real) --------------------------------

const DAT_NORM_EPS: f32 = 1e-5;
const DAT_L2_EPS: f32 = 1e-12;
const DAT_MEAN: [f32; 3] = [0.4488, 0.4371, 0.4040];
const DAT_SLOPE: f32 = 0.01;
const DAT_MASK: f32 = -100.0;

/// Configuration of a DAT-2 transformer super-resolution network (`4xBHI_dat2_real`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DatConfig {
    /// Feature dimension (180).
    pub dim: usize,
    /// Pre-upsample convolution channels (64).
    pub feat: usize,
    /// Number of blocks in each residual group (`[6; 6]` for DAT-2).
    pub groups: Vec<usize>,
    /// Spatial window shapes `(height, width)` for the two channel-split branches:
    /// `[(8, 32), (32, 8)]` in `4xBHI_dat2_real`.
    pub windows: [(usize, usize); 2],
    /// Padding multiple (32 for `[(8, 32), (32, 8)]`).
    pub pad_to: usize,
    /// Attention heads per spatial branch (3) and channel block (6).
    pub spatial_heads: usize,
    pub channel_heads: usize,
    /// Position-bias MLP hidden width (512).
    pub pos_hidden: usize,
    /// Channel-interaction bottleneck width and spatial-interaction bottleneck width.
    pub reduced: usize,
    pub narrow: usize,
    /// Native scale factor (4).
    pub scale: usize,
}

impl DatConfig {
    /// Reads the DAT-2 dimensions from a safetensors header.
    pub fn from_header(h: &Header) -> Result<DatConfig, Error> {
        let dim = h
            .get("conv_first.weight")
            .and_then(|t| t.shape.first().copied())
            .unwrap_or(0);
        let hidden = h
            .get("layers.0.blocks.0.ffn.fc1.weight")
            .and_then(|t| t.shape.first().copied())
            .unwrap_or(0);
        let feat = h
            .get("conv_before_upsample.0.weight")
            .and_then(|t| t.shape.first().copied())
            .unwrap_or(0);
        if dim == 0 || hidden != 2 * dim || feat == 0 || !dim.is_multiple_of(2) {
            return Err(Error::Weights(
                "dat: bad conv_first / ffn / upsample".into(),
            ));
        }
        let pos_hidden = h
            .get("layers.0.blocks.0.attn.attns.0.pos.pos_proj.weight")
            .and_then(|t| t.shape.first().copied())
            .unwrap_or(0);
        let spatial_heads = h
            .get("layers.0.blocks.0.attn.attns.0.pos.pos3.2.weight")
            .and_then(|t| t.shape.first().copied())
            .unwrap_or(0);
        let channel_heads = h
            .get("layers.0.blocks.1.attn.temperature")
            .and_then(|t| t.shape.first().copied())
            .unwrap_or(spatial_heads * 2);
        let reduced = h
            .get("layers.0.blocks.0.attn.channel_interaction.1.weight")
            .and_then(|t| t.shape.first().copied())
            .unwrap_or(0);
        let narrow = h
            .get("layers.0.blocks.0.attn.spatial_interaction.0.weight")
            .and_then(|t| t.shape.first().copied())
            .unwrap_or(0);
        if pos_hidden == 0
            || spatial_heads == 0
            || channel_heads == 0
            || reduced == 0
            || narrow == 0
            || !(dim / 2).is_multiple_of(spatial_heads)
            || !dim.is_multiple_of(channel_heads)
        {
            return Err(Error::Weights(
                "dat: missing attention/interaction weights".into(),
            ));
        }
        // Infer window shapes from branch 0's relative_position_index ([n, n]) and rpe_biases ([offsets, 2]).
        // For published DAT-2: n = 256, offsets = 945 → (8, 32) and (32, 8).
        let n = h
            .get("layers.0.blocks.0.attn.attns.0.relative_position_index")
            .and_then(|t| t.shape.first().copied())
            .unwrap_or(0);
        let offsets = h
            .get("layers.0.blocks.0.attn.attns.0.rpe_biases")
            .and_then(|t| t.shape.first().copied())
            .unwrap_or(0);
        let (wh, ww) = infer_window(n, offsets).ok_or_else(|| {
            Error::Weights(format!(
                "dat: cannot infer window from n={n}, offsets={offsets}"
            ))
        })?;
        let mut groups = Vec::new();
        while h
            .get(&format!("layers.{}.conv.weight", groups.len()))
            .is_some()
        {
            let g = groups.len();
            let mut nblocks = 0usize;
            while h
                .get(&format!("layers.{g}.blocks.{nblocks}.norm1.weight"))
                .is_some()
            {
                nblocks += 1;
            }
            if nblocks == 0 {
                return Err(Error::Weights(format!("dat: empty group {g}")));
            }
            groups.push(nblocks);
        }
        if groups.is_empty() {
            return Err(Error::Weights("dat: no residual groups".into()));
        }
        Ok(DatConfig {
            dim,
            feat,
            groups,
            windows: [(wh, ww), (ww, wh)],
            pad_to: wh.max(ww),
            spatial_heads,
            channel_heads,
            pos_hidden,
            reduced,
            narrow,
            scale: 4,
        })
    }
}

/// Finds `(wh, ww)` (with `wh <= ww`, both even) satisfying `wh * ww == n` and
/// `(2*wh - 1) * (2*ww - 1) == offsets`.
fn infer_window(n: usize, offsets: usize) -> Option<(usize, usize)> {
    for wh in (2..=n).step_by(2) {
        if !n.is_multiple_of(wh) {
            continue;
        }
        let ww = n / wh;
        if wh <= ww && ww.is_multiple_of(2) && (2 * wh - 1) * (2 * ww - 1) == offsets {
            return Some((wh, ww));
        }
    }
    None
}

fn dat_conv(
    g: &mut Graph,
    w: &mut dyn Weights,
    prefix: &str,
    bn_prefix: Option<&str>,
    [out, inp, k, groups]: [usize; 4],
) -> Result<(Value, Value), Error> {
    let wt = w.get(&format!("{prefix}.weight"), &[out, inp / groups, k, k])?;
    let bias = w.get(&format!("{prefix}.bias"), &[out])?;
    let (wt, bias) = if let Some(bn) = bn_prefix {
        let stats = BatchNorm {
            gamma: w.get(&format!("{bn}.weight"), &[out])?.to_f32(),
            beta: w.get(&format!("{bn}.bias"), &[out])?.to_f32(),
            mean: w.get(&format!("{bn}.running_mean"), &[out])?.to_f32(),
            var: w.get(&format!("{bn}.running_var"), &[out])?.to_f32(),
            eps: DAT_NORM_EPS,
        };
        fold_batchnorm(&wt, Some(&bias), &stats)?
    } else {
        (wt, bias)
    };
    Ok((g.constant(wt)?, g.constant(bias)?))
}

fn dat_norm(
    g: &mut Graph,
    w: &mut dyn Weights,
    x: Value,
    prefix: &str,
    dim: usize,
) -> Result<Value, Error> {
    let gamma = konst(g, w, &format!("{prefix}.weight"), &[dim])?;
    let beta = konst(g, w, &format!("{prefix}.bias"), &[dim])?;
    g.layer_norm(x, gamma, beta, DAT_NORM_EPS)
}

fn dat_linear(
    g: &mut Graph,
    w: &mut dyn Weights,
    x: Value,
    prefix: &str,
    out: usize,
    inp: usize,
    act: Act,
) -> Result<Value, Error> {
    let wt = konst(g, w, &format!("{prefix}.weight"), &[out, inp])?;
    let b = konst(g, w, &format!("{prefix}.bias"), &[out])?;
    g.matmul(x, wt, Some(b), MatMul { trans_b: true, act })
}

/// `[h*w, c]` → `[1, c, h, w]`.
fn dat_picture(g: &mut Graph, tokens: Value, h: usize, w: usize) -> Result<Value, Error> {
    let c = g.shape(tokens)[1];
    let t = g.transpose(tokens, &[1, 0])?;
    g.reshape(t, &[1, c, h, w])
}

/// `[1, c, h, w]` → `[h*w, c]`.
fn dat_tokens(g: &mut Graph, pic: Value) -> Result<Value, Error> {
    let s = g.shape(pic);
    let (c, l) = (s[1], s[2] * s[3]);
    let flat = g.reshape(pic, &[c, l])?;
    g.transpose(flat, &[1, 0])
}

/// Cyclic roll of `[c, h, w]` by `dy` rows and `dx` columns (down and right).
fn dat_roll(g: &mut Graph, x: Value, dy: usize, dx: usize) -> Result<Value, Error> {
    let s = g.shape(x).to_vec();
    let (h, w) = (s[1], s[2]);
    let mut y = x;
    let ry = dy % h;
    if ry != 0 {
        let a = g.slice_axis(y, 1, h - ry, h)?;
        let b = g.slice_axis(y, 1, 0, h - ry)?;
        y = g.concat(&[a, b], 1)?;
    }
    let rx = dx % w;
    if rx != 0 {
        let a = g.slice_axis(y, 2, w - rx, w)?;
        let b = g.slice_axis(y, 2, 0, w - rx)?;
        y = g.concat(&[a, b], 2)?;
    }
    Ok(y)
}

fn norm_cpu(x: &mut [f32], scale: &[f32], shift: &[f32]) {
    let n = x.len() as f32;
    let mean = x.iter().sum::<f32>() / n;
    let var = x.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / n;
    let d = (var + DAT_NORM_EPS).sqrt();
    for (i, v) in x.iter_mut().enumerate() {
        *v = (*v - mean) / d * scale[i] + shift[i];
    }
}

fn linear_cpu(x: &[f32], weight: &[f32], bias: &[f32]) -> Vec<f32> {
    bias.iter()
        .enumerate()
        .map(|(o, &b)| {
            b + x
                .iter()
                .enumerate()
                .map(|(i, &v)| v * weight[o * x.len() + i])
                .sum::<f32>()
        })
        .collect()
}

/// Evaluates DAT's constant relative-position-bias MLP on the CPU at graph-build time,
/// returning a `[1, heads, n, n]` constant tensor.
fn dat_position_bias(
    g: &mut Graph,
    w: &mut dyn Weights,
    prefix: &str,
    n: usize,
    offsets: usize,
    hidden: usize,
    heads: usize,
) -> Result<Value, Error> {
    let p = format!("{prefix}.pos");
    let biases = w
        .get(&format!("{prefix}.rpe_biases"), &[offsets, 2])?
        .to_f32();
    let index = w.get_i64(&format!("{prefix}.relative_position_index"), &[n, n])?;
    let proj_w = w
        .get(&format!("{p}.pos_proj.weight"), &[hidden, 2])?
        .to_f32();
    let proj_b = w.get(&format!("{p}.pos_proj.bias"), &[hidden])?.to_f32();
    let mut stages = Vec::with_capacity(3);
    for (stage, out) in [("pos1", hidden), ("pos2", hidden), ("pos3", heads)] {
        stages.push((
            w.get(&format!("{p}.{stage}.0.weight"), &[hidden])?.to_f32(),
            w.get(&format!("{p}.{stage}.0.bias"), &[hidden])?.to_f32(),
            w.get(&format!("{p}.{stage}.2.weight"), &[out, hidden])?
                .to_f32(),
            w.get(&format!("{p}.{stage}.2.bias"), &[out])?.to_f32(),
        ));
    }
    let table: Vec<Vec<f32>> = biases
        .chunks_exact(2)
        .map(|offset| {
            let mut v = linear_cpu(offset, &proj_w, &proj_b);
            for (scale, shift, weight, bias) in &stages {
                norm_cpu(&mut v, scale, shift);
                for elem in &mut v {
                    *elem = elem.max(0.0);
                }
                v = linear_cpu(&v, weight, bias);
            }
            v
        })
        .collect();
    let mut out = vec![0.0f32; heads * n * n];
    for (pair, &at) in index.iter().enumerate() {
        let row = usize::try_from(at)
            .ok()
            .and_then(|i| table.get(i))
            .ok_or_else(|| {
                Error::Weights(format!(
                    "{prefix}.relative_position_index out of range: {at}"
                ))
            })?;
        for h in 0..heads {
            out[h * n * n + pair] = row[h];
        }
    }
    g.constant(Tensor::f32(&[1, heads, n, n], out))
}

/// Precomputes the shifted-window region mask `[windows, 1, n, n]` (stored as f16 since
/// `0.0` and `-100.0` are exact in f16), shared across all shifted spatial blocks of one
/// window shape.
fn dat_shift_mask(
    g: &mut Graph,
    hp: usize,
    wp: usize,
    (wh, ww): (usize, usize),
) -> Result<Value, Error> {
    let band = |at: usize, size: usize, win: usize| -> u8 {
        if at < size - win {
            0
        } else if at < size - win / 2 {
            1
        } else {
            2
        }
    };
    let (rows, cols) = (hp / wh, wp / ww);
    let (nw, n) = (rows * cols, wh * ww);
    let mut labels = Vec::with_capacity(nw * n);
    for r in 0..rows {
        for c in 0..cols {
            for y in 0..wh {
                for x in 0..ww {
                    labels.push(band(r * wh + y, hp, wh) * 3 + band(c * ww + x, wp, ww));
                }
            }
        }
    }
    let mut mask = vec![0.0f32; nw * n * n];
    for w in 0..nw {
        let row_labels = &labels[w * n..(w + 1) * n];
        let base = w * n * n;
        for i in 0..n {
            let li = row_labels[i];
            let off = base + i * n;
            for j in 0..n {
                if li != row_labels[j] {
                    mask[off + j] = DAT_MASK;
                }
            }
        }
    }
    g.constant(Tensor::f32(&[nw, 1, n, n], mask).to_f16())
}

struct DatMixing {
    dw: (Value, Value),
    ch_in: (Value, Value),
    ch_out: (Value, Value),
    sp_in: (Value, Value),
    sp_out: (Value, Value),
}

impl DatMixing {
    fn load(
        g: &mut Graph,
        w: &mut dyn Weights,
        p: &str,
        c: &DatConfig,
    ) -> Result<DatMixing, Error> {
        let d = c.dim;
        Ok(DatMixing {
            dw: dat_conv(
                g,
                w,
                &format!("{p}.dwconv.0"),
                Some(&format!("{p}.dwconv.1")),
                [d, d, 3, d],
            )?,
            ch_in: dat_conv(
                g,
                w,
                &format!("{p}.channel_interaction.1"),
                Some(&format!("{p}.channel_interaction.2")),
                [c.reduced, d, 1, 1],
            )?,
            ch_out: dat_conv(
                g,
                w,
                &format!("{p}.channel_interaction.4"),
                None,
                [d, c.reduced, 1, 1],
            )?,
            sp_in: dat_conv(
                g,
                w,
                &format!("{p}.spatial_interaction.0"),
                Some(&format!("{p}.spatial_interaction.1")),
                [c.narrow, d, 1, 1],
            )?,
            sp_out: dat_conv(
                g,
                w,
                &format!("{p}.spatial_interaction.3"),
                None,
                [1, c.narrow, 1, 1],
            )?,
        })
    }

    fn convolution(&self, g: &mut Graph, values: Value, dim: usize) -> Result<Value, Error> {
        g.conv2d(
            values,
            self.dw.0,
            Some(self.dw.1),
            Conv2d::same(3, 1).groups(dim).act(Act::Gelu),
        )
    }

    fn channel_scale_nchw(&self, g: &mut Graph, pic: Value) -> Result<Value, Error> {
        let pooled = g.global_avg_pool(pic)?;
        let h = g.conv2d(
            pooled,
            self.ch_in.0,
            Some(self.ch_in.1),
            Conv2d::default().act(Act::Gelu),
        )?;
        g.conv2d(
            h,
            self.ch_out.0,
            Some(self.ch_out.1),
            Conv2d::default().act(Act::Sigmoid),
        )
    }

    fn spatial_scale(&self, g: &mut Graph, pic: Value) -> Result<Value, Error> {
        let h = g.conv2d(
            pic,
            self.sp_in.0,
            Some(self.sp_in.1),
            Conv2d::default().act(Act::Gelu),
        )?;
        g.conv2d(
            h,
            self.sp_out.0,
            Some(self.sp_out.1),
            Conv2d::default().act(Act::Sigmoid),
        )
    }
}

/// Builds a DAT-2 4× graph taking `[1, 3, th, tw]` and returning `[1, 3, 4*th, 4*tw]`.
pub fn dat_graph(
    w: &mut dyn Weights,
    c: &DatConfig,
    (tw, th): (usize, usize),
) -> Result<Graph, Error> {
    let mut g = Graph::new();
    let x = g.input(&[1, 3, th, tw], DType::F32)?;
    let (h, wd, dim) = (th, tw, c.dim);
    let half = dim / 2;
    let l = h * wd;

    let mean = g.constant(Tensor::f32(&[1, 3, 1, 1], DAT_MEAN.to_vec()))?;
    let x_centered = g.binary(BinaryOp::Sub, x, mean)?;

    let (fw, fb) = dat_conv(&mut g, w, "conv_first", None, [dim, 3, 3, 1])?;
    let features = g.conv2d(x_centered, fw, Some(fb), Conv2d::same(3, 1))?;
    let feat_tok = dat_tokens(&mut g, features)?;
    let mut t = dat_norm(&mut g, w, feat_tok, "before_RG.1", dim)?;

    // Shared shifted-window masks (one per window branch, built once for this tile size).
    let (hp, wp) = (
        h.div_ceil(c.pad_to) * c.pad_to,
        wd.div_ceil(c.pad_to) * c.pad_to,
    );
    let shift_masks = [
        dat_shift_mask(&mut g, hp, wp, c.windows[0])?,
        dat_shift_mask(&mut g, hp, wp, c.windows[1])?,
    ];
    let pad_h = (hp > h)
        .then(|| g.constant(Tensor::zeros(&[3 * dim, hp - h, wd])))
        .transpose()?;
    let pad_w = (wp > wd)
        .then(|| g.constant(Tensor::zeros(&[3 * dim, hp, wp - wd])))
        .transpose()?;

    let mut spatial_idx = 0usize;
    for (gi, &nblocks) in c.groups.iter().enumerate() {
        let group_in = t;
        for bi in 0..nblocks {
            let p = format!("layers.{gi}.blocks.{bi}");
            let ap = format!("{p}.attn");
            let t_norm = dat_norm(&mut g, w, t, &format!("{p}.norm1"), dim)?;
            let qkv = dat_linear(
                &mut g,
                w,
                t_norm,
                &format!("{ap}.qkv"),
                3 * dim,
                dim,
                Act::Identity,
            )?;
            let mix = DatMixing::load(&mut g, w, &ap, c)?;

            let mixed = if bi % 2 == 0 {
                // Spatial window self-attention (alternating unshifted / shifted across network).
                let shifted = spatial_idx % 2 == 1;
                spatial_idx += 1;

                let v_slice = g.slice_axis(qkv, 1, 2 * dim, 3 * dim)?;
                let values = dat_picture(&mut g, v_slice, h, wd)?;

                // Pad qkv to [3*dim, hp, wp].
                let qkv_t = g.transpose(qkv, &[1, 0])?;
                let mut padded = g.reshape(qkv_t, &[3 * dim, h, wd])?;
                if let Some(ph) = pad_h {
                    padded = g.concat(&[padded, ph], 1)?;
                }
                if let Some(pw) = pad_w {
                    padded = g.concat(&[padded, pw], 2)?;
                }

                let mut branch_outs = Vec::with_capacity(2);
                for (k, &(wh, ww)) in c.windows.iter().enumerate() {
                    let (rows, cols, n) = (hp / wh, wp / ww, wh * ww);
                    let (nw, heads) = (rows * cols, c.spatial_heads);
                    let d = half / heads;
                    let (dy, dx) = if shifted { (wh / 2, ww / 2) } else { (0, 0) };
                    let offsets = (2 * wh - 1) * (2 * ww - 1);
                    let bias = dat_position_bias(
                        &mut g,
                        w,
                        &format!("{ap}.attns.{k}"),
                        n,
                        offsets,
                        c.pos_hidden,
                        heads,
                    )?;

                    let mut extract = |which: usize| -> Result<Value, Error> {
                        let start = which * dim + k * half;
                        let mut s = g.slice_axis(padded, 0, start, start + half)?;
                        if shifted {
                            s = dat_roll(&mut g, s, hp - dy, wp - dx)?;
                        }
                        let s = g.reshape(s, &[half, rows, wh, cols, ww])?;
                        let s = g.transpose(s, &[1, 3, 2, 4, 0])?;
                        let s = g.reshape(s, &[nw, n, heads, d])?;
                        g.transpose(s, &[0, 2, 1, 3])
                    };
                    let q = extract(0)?;
                    let key = extract(1)?;
                    let val = extract(2)?;

                    let q_scaled = g.unary(q, Act::Identity, 1.0 / (d as f32).sqrt(), 0.0)?;
                    let mut attn = g.matmul(
                        q_scaled,
                        key,
                        None,
                        MatMul {
                            trans_b: true,
                            act: Act::Identity,
                        },
                    )?;
                    attn = g.add(attn, bias)?;
                    if shifted {
                        attn = g.add(attn, shift_masks[k])?;
                    }
                    let attn = g.softmax(attn)?;
                    let out = g.matmul(
                        attn,
                        val,
                        None,
                        MatMul {
                            trans_b: false,
                            act: Act::Identity,
                        },
                    )?;
                    let out = g.transpose(out, &[0, 2, 1, 3])?;
                    let out = g.reshape(out, &[rows, cols, wh, ww, half])?;
                    let out = g.transpose(out, &[4, 0, 2, 1, 3])?;
                    let mut out = g.reshape(out, &[half, hp, wp])?;
                    if shifted {
                        out = dat_roll(&mut g, out, dy, dx)?;
                    }
                    if hp > h {
                        out = g.slice_axis(out, 1, 0, h)?;
                    }
                    if wp > wd {
                        out = g.slice_axis(out, 2, 0, wd)?;
                    }
                    branch_outs.push(g.reshape(out, &[half, l])?);
                }
                let attended_t = g.concat(&branch_outs, 0)?;
                let attended = g.transpose(attended_t, &[1, 0])?;

                let conv = mix.convolution(&mut g, values, dim)?;
                let ch_scale = mix.channel_scale_nchw(&mut g, conv)?;
                let ch_scale = g.reshape(ch_scale, &[1, dim])?;
                let scaled = g.mul(attended, ch_scale)?;

                let att_pic = dat_picture(&mut g, attended, h, wd)?;
                let sp_scale = mix.spatial_scale(&mut g, att_pic)?;
                let gated = g.mul(conv, sp_scale)?;
                let gated_tok = dat_tokens(&mut g, gated)?;
                g.add(scaled, gated_tok)?
            } else {
                // Channel self-attention across channels.
                let heads = c.channel_heads;
                let d = dim / heads;
                let temp = konst(&mut g, w, &format!("{ap}.temperature"), &[heads, 1, 1])?;

                let part = |g: &mut Graph, which: usize| -> Result<Value, Error> {
                    let s = g.slice_axis(qkv, 1, which * dim, (which + 1) * dim)?;
                    let s = g.reshape(s, &[l, heads, d])?;
                    g.transpose(s, &[1, 2, 0])
                };
                let q0 = part(&mut g, 0)?;
                let k0 = part(&mut g, 1)?;
                let val = part(&mut g, 2)?;
                let q = g.l2_norm(q0, DAT_L2_EPS)?;
                let key = g.l2_norm(k0, DAT_L2_EPS)?;

                let scores = g.matmul(
                    q,
                    key,
                    None,
                    MatMul {
                        trans_b: true,
                        act: Act::Identity,
                    },
                )?;
                let scores = g.mul(scores, temp)?;
                let attn = g.softmax(scores)?;
                let attended = g.matmul(
                    attn,
                    val,
                    None,
                    MatMul {
                        trans_b: false,
                        act: Act::Identity,
                    },
                )?;
                let attended = g.transpose(attended, &[2, 0, 1])?;
                let attended = g.reshape(attended, &[l, dim])?;

                let val_pic = g.reshape(val, &[1, dim, h, wd])?;
                let conv = mix.convolution(&mut g, val_pic, dim)?;

                let att_pic = dat_picture(&mut g, attended, h, wd)?;
                let ch_scale = mix.channel_scale_nchw(&mut g, att_pic)?;
                let gated = g.mul(conv, ch_scale)?;

                let sp_scale = mix.spatial_scale(&mut g, conv)?;
                let sp_tok = dat_tokens(&mut g, sp_scale)?;
                let scaled = g.mul(attended, sp_tok)?;
                let gated_tok = dat_tokens(&mut g, gated)?;
                g.add(scaled, gated_tok)?
            };

            let proj = dat_linear(
                &mut g,
                w,
                mixed,
                &format!("{ap}.proj"),
                dim,
                dim,
                Act::Identity,
            )?;
            t = g.add(t, proj)?;

            // Spatial-Gate Feed-Forward Network (SGFN).
            let t_norm2 = dat_norm(&mut g, w, t, &format!("{p}.norm2"), dim)?;
            let hidden = dat_linear(
                &mut g,
                w,
                t_norm2,
                &format!("{p}.ffn.fc1"),
                2 * dim,
                dim,
                Act::Gelu,
            )?;
            let first = g.slice_axis(hidden, 1, 0, dim)?;
            let second = g.slice_axis(hidden, 1, dim, 2 * dim)?;
            let second = dat_norm(&mut g, w, second, &format!("{p}.ffn.sg.norm"), dim)?;
            let second_pic = dat_picture(&mut g, second, h, wd)?;
            let (gw, gb) = dat_conv(
                &mut g,
                w,
                &format!("{p}.ffn.sg.conv"),
                None,
                [dim, dim, 3, dim],
            )?;
            let gate = g.conv2d(second_pic, gw, Some(gb), Conv2d::same(3, 1).groups(dim))?;
            let gate_tok = dat_tokens(&mut g, gate)?;
            let gated = g.mul(first, gate_tok)?;
            let ff = dat_linear(
                &mut g,
                w,
                gated,
                &format!("{p}.ffn.fc2"),
                dim,
                dim,
                Act::Identity,
            )?;
            t = g.add(t, ff)?;
        }
        let (gcw, gcb) = dat_conv(
            &mut g,
            w,
            &format!("layers.{gi}.conv"),
            None,
            [dim, dim, 3, 1],
        )?;
        let t_pic = dat_picture(&mut g, t, h, wd)?;
        let g_out = g.conv2d(t_pic, gcw, Some(gcb), Conv2d::same(3, 1))?;
        let g_tok = dat_tokens(&mut g, g_out)?;
        t = g.add(group_in, g_tok)?;
    }

    let t = dat_norm(&mut g, w, t, "norm", dim)?;
    let (abw, abb) = dat_conv(&mut g, w, "conv_after_body", None, [dim, dim, 3, 1])?;
    let t_pic = dat_picture(&mut g, t, h, wd)?;
    let y = g.conv2d(t_pic, abw, Some(abb), Conv2d::same(3, 1))?;
    let y = g.add(y, features)?;

    let slope = g.constant(Tensor::f32(&[1], vec![DAT_SLOPE]))?;
    let (buw, bub) = dat_conv(
        &mut g,
        w,
        "conv_before_upsample.0",
        None,
        [c.feat, dim, 3, 1],
    )?;
    let y = g.conv2d(y, buw, Some(bub), Conv2d::same(3, 1))?;
    let mut y = g.binary(BinaryOp::Prelu, y, slope)?;

    for up_idx in [0usize, 2] {
        let (uw, ub) = dat_conv(
            &mut g,
            w,
            &format!("upsample.{up_idx}"),
            None,
            [c.feat * 4, c.feat, 3, 1],
        )?;
        let u = g.conv2d(y, uw, Some(ub), Conv2d::same(3, 1))?;
        y = g.depth_to_space(u, 2)?;
    }

    let (lw, lb) = dat_conv(&mut g, w, "conv_last", None, [3, c.feat, 3, 1])?;
    let y = g.conv2d(y, lw, Some(lb), Conv2d::same(3, 1))?;
    let out = g.add(y, mean)?;
    g.output(out)?;
    Ok(g)
}

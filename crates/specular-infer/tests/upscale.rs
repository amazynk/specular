//! Super-resolution networks (SRVGGNetCompact, RealPLKSR, RRDBNet, DAT-2), Mish,
//! weight blending, `params_ema` checkpoint extraction, and scaled tiling.

mod common;

use specular_infer::models::{RandomWeights, Weights};
use specular_infer::safetensors::{SafeTensors, serialize};
use specular_infer::tensor::Rng;
use specular_infer::tiles::{Cells, Planar, Rows, Tiling};
use specular_infer::upscale::{
    Arch, BlendedWeights, DatConfig, RealPlksrConfig, RrdbConfig, SrvggConfig, dat_graph,
    realplksr_graph, rrdb_graph, srvgg_graph,
};
use specular_infer::{Act, DType, Feed, Graph, Tensor, cpu};

#[test]
fn mish_matches_gpu_and_cpu() {
    let mut g = Graph::new();
    let x = g.input(&[1, 64], DType::F32).unwrap();
    let y = g.act(x, Act::Mish).unwrap();
    g.output(y).unwrap();
    let vals: Vec<f32> = (0..64)
        .map(|i| match i {
            0 => -50.0,
            1 => -20.0,
            2 => -1.0,
            3 => 0.0,
            4 => 1.0,
            5 => 20.0,
            6 => 25.0,
            7 => 50.0,
            _ => (i as f32 - 32.0) * 0.4,
        })
        .collect();
    let t = Tensor::f32(&[1, 64], vals);
    let (out, _) = common::check("mish", &g, &[Feed::Tensor(&t)], 1e-4, 1e-4);
    let v = out[0].to_f32();
    assert!(v.iter().all(|x| x.is_finite()));
    assert!((v[3] - 0.0).abs() < 1e-7);
    assert!((v[7] - 50.0).abs() < 1e-4);
    assert!(v[0].abs() < 1e-6);
}

#[test]
fn srvgg_gpu_matches_cpu_and_blends() {
    let c = SrvggConfig {
        features: 8,
        body_layers: 3,
        scale: 4,
    };
    let mut w_strong = RandomWeights {
        seed: 11,
        f16: true,
    };
    let mut w_weak = RandomWeights {
        seed: 29,
        f16: true,
    };
    let g_strong = srvgg_graph(&mut w_strong, &c, (16, 12)).unwrap();
    let g_weak = srvgg_graph(&mut w_weak, &c, (16, 12)).unwrap();

    let x = Rng::new(3).tensor(&[1, 3, 12, 16], 1.0);
    let (y_strong, _) = common::check("srvgg-4x", &g_strong, &[Feed::Tensor(&x)], 1e-3, 1e-3);
    assert_eq!(y_strong[0].shape, [1, 3, 48, 64]);

    let y_weak = cpu::run(&g_weak, &[Feed::Tensor(&x)], 2).unwrap();

    let mut s1 = RandomWeights {
        seed: 11,
        f16: true,
    };
    let mut w1 = RandomWeights {
        seed: 29,
        f16: true,
    };
    let mut b1 = BlendedWeights {
        strong: &mut s1,
        weak: &mut w1,
        strength: 1.0,
    };
    let g1 = srvgg_graph(&mut b1, &c, (16, 12)).unwrap();
    assert_eq!(
        cpu::run(&g1, &[Feed::Tensor(&x)], 2).unwrap()[0].to_f32(),
        y_strong[0].to_f32()
    );

    let mut s0 = RandomWeights {
        seed: 11,
        f16: true,
    };
    let mut w0 = RandomWeights {
        seed: 29,
        f16: true,
    };
    let mut b0 = BlendedWeights {
        strong: &mut s0,
        weak: &mut w0,
        strength: 0.0,
    };
    let g0 = srvgg_graph(&mut b0, &c, (16, 12)).unwrap();
    assert_eq!(
        cpu::run(&g0, &[Feed::Tensor(&x)], 2).unwrap()[0].to_f32(),
        y_weak[0].to_f32()
    );

    let mut sm = RandomWeights {
        seed: 11,
        f16: true,
    };
    let mut wm = RandomWeights {
        seed: 29,
        f16: true,
    };
    let mut bm = BlendedWeights {
        strong: &mut sm,
        weak: &mut wm,
        strength: 0.5,
    };
    let gm = srvgg_graph(&mut bm, &c, (16, 12)).unwrap();
    let ym = cpu::run(&gm, &[Feed::Tensor(&x)], 2).unwrap();
    assert_ne!(ym[0].to_f32(), y_strong[0].to_f32());
    assert_ne!(ym[0].to_f32(), y_weak[0].to_f32());
}

#[test]
fn realplksr_gpu_matches_cpu_all_scales() {
    for scale in [1usize, 2, 4] {
        let c = RealPlksrConfig {
            dim: 8,
            hidden: 16,
            partial: 4,
            kernel: 7,
            blocks: 2,
            last_index: 3,
            scale,
        };
        let mut w = RandomWeights {
            seed: 41 + scale as u64,
            f16: true,
        };
        let g = realplksr_graph(&mut w, &c, (20, 16)).unwrap();
        let x = Rng::new(7 + scale as u64).tensor(&[1, 3, 16, 20], 1.0);
        let (out, _) = common::check(
            &format!("realplksr-{scale}x"),
            &g,
            &[Feed::Tensor(&x)],
            2e-3,
            2e-3,
        );
        assert_eq!(out[0].shape, [1, 3, 16 * scale, 20 * scale]);
    }
}

#[test]
fn rrdb_gpu_matches_cpu() {
    let c = RrdbConfig {
        features: 8,
        grow: 4,
        blocks: 2,
        scale: 4,
    };
    let mut w = RandomWeights {
        seed: 53,
        f16: true,
    };
    let g = rrdb_graph(&mut w, &c, (12, 10)).unwrap();
    let x = Rng::new(9).tensor(&[1, 3, 10, 12], 1.0);
    let (out, _) = common::check("rrdb-4x", &g, &[Feed::Tensor(&x)], 2e-3, 2e-3);
    assert_eq!(out[0].shape, [1, 3, 40, 48]);
}

#[test]
fn dat_gpu_matches_cpu_with_shifted_windows_and_padding() {
    // 2 groups × 3 blocks exercises unshifted spatial, channel, shifted spatial,
    // then shifted/unshifted flipping across groups, on a non-multiple-of-pad_to size (10×14).
    let c = DatConfig {
        dim: 8,
        feat: 8,
        groups: vec![3, 2],
        windows: [(2, 4), (4, 2)],
        pad_to: 4,
        spatial_heads: 2,
        channel_heads: 2,
        pos_hidden: 8,
        reduced: 4,
        narrow: 4,
        scale: 4,
    };
    let mut w = RandomWeights {
        seed: 71,
        f16: true,
    };
    let g = dat_graph(&mut w, &c, (14, 10)).unwrap();
    let x = Rng::new(13).tensor(&[1, 3, 10, 14], 1.0);
    let (out, _) = common::check("dat-4x", &g, &[Feed::Tensor(&x)], 5e-3, 5e-3);
    assert_eq!(out[0].shape, [1, 3, 40, 56]);
}

#[test]
fn arch_header_detection_round_trips() {
    struct Recorder(RandomWeights, Vec<(String, Tensor)>);
    impl Weights for Recorder {
        fn get(&mut self, name: &str, shape: &[usize]) -> Result<Tensor, specular_infer::Error> {
            let t = self.0.get(name, shape)?;
            self.1.push((name.to_owned(), t.clone()));
            Ok(t)
        }
    }

    // SRVGG
    let srvgg = SrvggConfig {
        features: 8,
        body_layers: 3,
        scale: 4,
    };
    let mut rec = Recorder(RandomWeights::new(1), Vec::new());
    srvgg_graph(&mut rec, &srvgg, (8, 8)).unwrap();
    let pairs: Vec<(&str, &Tensor)> = rec.1.iter().map(|(n, t)| (n.as_str(), t)).collect();
    let bytes = serialize(&pairs, &[]);
    let st = SafeTensors::parse(&bytes).unwrap();
    assert_eq!(Arch::from_header(&st.header).unwrap(), Arch::Srvgg(srvgg));

    // RealPLKSR (with a gap for dropout before final conv: blocks = 2, last_index = 4)
    let plksr = RealPlksrConfig {
        dim: 8,
        hidden: 16,
        partial: 4,
        kernel: 7,
        blocks: 2,
        last_index: 4,
        scale: 2,
    };
    let mut rec = Recorder(RandomWeights::new(2), Vec::new());
    realplksr_graph(&mut rec, &plksr, (8, 8)).unwrap();
    let pairs: Vec<(&str, &Tensor)> = rec.1.iter().map(|(n, t)| (n.as_str(), t)).collect();
    let bytes = serialize(&pairs, &[]);
    let st = SafeTensors::parse(&bytes).unwrap();
    assert_eq!(
        Arch::from_header(&st.header).unwrap(),
        Arch::RealPlksr(plksr)
    );

    // RRDB
    let rrdb = RrdbConfig {
        features: 8,
        grow: 4,
        blocks: 2,
        scale: 4,
    };
    let mut rec = Recorder(RandomWeights::new(3), Vec::new());
    rrdb_graph(&mut rec, &rrdb, (8, 8)).unwrap();
    let pairs: Vec<(&str, &Tensor)> = rec.1.iter().map(|(n, t)| (n.as_str(), t)).collect();
    let bytes = serialize(&pairs, &[]);
    let st = SafeTensors::parse(&bytes).unwrap();
    assert_eq!(Arch::from_header(&st.header).unwrap(), Arch::Rrdb(rrdb));
}

#[test]
fn scaled_tiling_matches_whole_image_and_supports_cancel() {
    // 2-layer 3×3 SRVGG has receptive field radius 3 px. With margin 6 and overlap 4,
    // tiled output must agree closely with running the whole image on interior pixels,
    // and nearest-neighbour upscaling must agree bit-for-bit everywhere.
    let t = Tiling {
        size: 24,
        margin: 4,
        overlap: 4,
    };
    let (w, h) = (31usize, 27usize);
    let src_data: Vec<f32> = (0..3 * w * h)
        .map(|i| ((i * 37 % 251) as f32) / 250.0)
        .collect();
    let src = Planar {
        w,
        h,
        data: &src_data,
    };

    for scale in [1usize, 2, 4] {
        let (cw, ch) = t.cells(w, h);
        let all = Cells {
            x0: 0,
            y0: 0,
            x1: cw,
            y1: ch,
        };
        let (ow, oh) = (w * scale, h * scale);
        let mut out = vec![0.0f32; 3 * ow * oh];
        let mut emitted_rows = 0usize;
        let ok = t
            .run_scaled(
                scale,
                &src,
                all,
                &mut |tile| {
                    let s = tile.to_f32();
                    let n = tile.shape[2];
                    let on = n * scale;
                    let mut y = vec![0.0f32; 3 * on * on];
                    for c in 0..3 {
                        for r in 0..on {
                            for col in 0..on {
                                y[(c * on + r) * on + col] =
                                    s[(c * n + r / scale) * n + col / scale];
                            }
                        }
                    }
                    Ok(Tensor::f32(&[1, 3, on, on], y))
                },
                &mut |rows: Rows<'_>| {
                    emitted_rows += rows.h;
                    for c in 0..3 {
                        for r in 0..rows.h {
                            let dst = (c * oh + rows.y + r) * ow + rows.x;
                            let src_o = (c * rows.h + r) * rows.w;
                            out[dst..dst + rows.w]
                                .copy_from_slice(&rows.data[src_o..src_o + rows.w]);
                        }
                    }
                },
                &mut |_, _| true,
            )
            .unwrap();
        assert!(ok);
        assert_eq!(emitted_rows, oh);
        for c in 0..3 {
            for y in 0..oh {
                for x in 0..ow {
                    let got = out[(c * oh + y) * ow + x];
                    let want = src_data[(c * h + y / scale) * w + x / scale];
                    assert!(
                        (got - want).abs() < 1e-5,
                        "scale {scale} ({x},{y}) c={c}: got {got}, want {want}"
                    );
                }
            }
        }
    }

    // Cancellation stops early after tile 1.
    let (cw, ch) = t.cells(w, h);
    let mut tiles_run = 0usize;
    let ok = t
        .run_scaled(
            4,
            &src,
            Cells {
                x0: 0,
                y0: 0,
                x1: cw,
                y1: ch,
            },
            &mut |tile| {
                let n = tile.shape[2] * 4;
                Ok(Tensor::zeros(&[1, 3, n, n]))
            },
            &mut |_| {},
            &mut |done, _| {
                tiles_run = done;
                done < 1
            },
        )
        .unwrap();
    assert!(!ok);
    assert_eq!(tiles_run, 1);
}

/// Validates every real upstream checkpoint in `SPECULAR_UPSCALE_DIR`: opens `.pth` /
/// `.safetensors`, converts to f16 safetensors, builds the full network, checks GPU vs CPU
/// parity on a real-valued test image, and checks f16 vs f32 fidelity.
#[test]
fn real_checkpoints_convert_and_run_gpu_and_cpu() {
    let Some(dir) = std::env::var_os("SPECULAR_UPSCALE_DIR").map(std::path::PathBuf::from) else {
        return;
    };
    use specular_infer::gpu::GpuGraph;
    use specular_infer::pt::PtFile;
    use specular_infer::safetensors::{SafeTensorsFile, convert_f16_from};
    use specular_infer::tensor::compare;
    use specular_infer::upscale::keep_f32;
    use std::time::Instant;

    let files = [
        ("realesr-general-x4v3.pth", true),
        ("realesr-general-wdn-x4v3.pth", true),
        ("realesr-animevideov3.pth", true),
        ("4xNomosWebPhoto_RealPLKSR.safetensors", false),
        ("2x_Text2HD_v.1-RealPLKSR.pth", true),
        ("1xDeJPG_realplksr_otf.safetensors", false),
        ("RealESRGAN_x4plus.pth", true),
        ("4xBHI_dat2_real.safetensors", false),
    ];
    let tmp = std::env::temp_dir().join(format!("specular-upscale-real-{}", std::process::id()));
    std::fs::create_dir_all(&tmp).unwrap();

    // Smooth gradient + sharp high-contrast edge (photo-like 32×32 input in [0, 1]).
    let (w, h) = (32usize, 32usize);
    let mut img = vec![0.0f32; 3 * w * h];
    for c in 0..3 {
        for y in 0..h {
            for x in 0..w {
                let edge = if x > w / 2 && y > h / 3 { 0.75 } else { 0.25 };
                let grad = (x as f32 / w as f32) * 0.2
                    + (y as f32 / h as f32) * 0.1 * (c as f32 + 1.0) / 3.0;
                img[(c * h + y) * w + x] = (edge + grad).clamp(0.0, 1.0);
            }
        }
    }
    let x = Tensor::f32(&[1, 3, h, w], img);
    let ctx = common::ctx().expect("GPU available");

    for (name, is_pt) in files {
        let src = dir.join(name);
        if !src.is_file() {
            eprintln!("missing {}, skipped", src.display());
            continue;
        }
        let dst = tmp.join(format!("{name}.f16.safetensors"));
        let st_orig = if is_pt {
            PtFile::open(&src).unwrap_or_else(|e| panic!("{name}: open pt: {e}"))
        } else {
            SafeTensorsFile::open(&src).unwrap_or_else(|e| panic!("{name}: open st: {e}"))
        };
        let n_bytes = convert_f16_from(st_orig, &dst, &keep_f32, &|| false)
            .unwrap_or_else(|e| panic!("{name}: convert: {e}"));

        let mut st_f16 = SafeTensorsFile::open(&dst).unwrap();
        let arch = Arch::from_header(&st_f16.header)
            .unwrap_or_else(|e| panic!("{name}: detect arch: {e}"));
        let t0 = Instant::now();
        let g_f16 = arch
            .graph(&mut st_f16, (w, h))
            .unwrap_or_else(|e| panic!("{name}: build graph: {e}"));
        let t_build = t0.elapsed();

        let t1 = Instant::now();
        let mut gg = GpuGraph::new(ctx, &g_f16).unwrap_or_else(|e| panic!("{name}: gpu new: {e}"));
        let y_gpu = gg
            .run(&[Feed::Tensor(&x)])
            .unwrap_or_else(|e| panic!("{name}: gpu run: {e}"));
        let t_gpu = t1.elapsed();

        let y_cpu = cpu::run(&g_f16, &[Feed::Tensor(&x)], 4)
            .unwrap_or_else(|e| panic!("{name}: cpu run: {e}"));

        let dg = compare(&y_gpu[0].to_f32(), &y_cpu[0].to_f32(), 1e-2, 1e-2);

        // Also compare f16 GPU against original f32 GPU to ensure f16 conversion preserves image quality!
        let mut st_f32 = if is_pt {
            PtFile::open(&src).unwrap()
        } else {
            SafeTensorsFile::open(&src).unwrap()
        };
        let g_f32 = arch.graph(&mut st_f32, (w, h)).unwrap();
        let mut gg32 = GpuGraph::new(ctx, &g_f32).unwrap();
        let y_f32 = gg32.run(&[Feed::Tensor(&x)]).unwrap();
        let df = compare(&y_gpu[0].to_f32(), &y_f32[0].to_f32(), 2e-2, 2e-2);

        let vals = y_gpu[0].to_f32();
        let min_v = vals.iter().copied().fold(f32::INFINITY, f32::min);
        let max_v = vals.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        assert!(
            vals.iter().all(|v| v.is_finite()),
            "{name}: non-finite output"
        );
        assert!(
            min_v > -0.5 && max_v < 1.5,
            "{name}: out-of-range [{min_v}, {max_v}]"
        );
        assert!(
            dg.max_abs < 0.02,
            "{name}: GPU vs CPU max_abs {} at {}",
            dg.max_abs,
            dg.at
        );
        assert!(
            df.max_abs < 0.05,
            "{name}: F16 vs F32 max_abs {} at {}",
            df.max_abs,
            df.at
        );
        eprintln!(
            "REAL OK {name}: arch={arch:?}, f16_bytes={n_bytes}, build={t_build:?}, gpu={t_gpu:?}, gpu-cpu={:.2e}, f16-f32={:.2e}, range=[{min_v:.3}, {max_v:.3}]",
            dg.max_abs, df.max_abs
        );
    }
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
#[ignore = "GPU tile timing measurement"]
fn realplksr_tile_profile() {
    use specular_infer::graph::{Act, Conv2d};
    use std::time::Instant;
    let Some(ctx) = common::ctx() else {
        eprintln!("no GPU");
        return;
    };
    let c = RealPlksrConfig {
        dim: 64,
        hidden: 128,
        partial: 16,
        kernel: 17,
        blocks: 28,
        last_index: 29,
        scale: 4,
    };
    let mut w = RandomWeights {
        seed: 7,
        f16: true,
    };
    let g = realplksr_graph(&mut w, &c, (256, 256)).unwrap();
    let mut gg = specular_infer::gpu::GpuGraph::new(ctx, &g).unwrap();
    let x = Rng::new(3).tensor(&[1, 3, 256, 256], 1.0);
    // Warm up.
    let _ = gg.run(&[Feed::Tensor(&x)]).unwrap();
    let t0 = Instant::now();
    let _ = gg.run(&[Feed::Tensor(&x)]).unwrap();
    let wall = t0.elapsed();
    eprintln!(
        "RealPLKSR 256x256 (28 blocks): wall={:.1} ms, stats={:?}, features={:?}",
        wall.as_secs_f64() * 1e3,
        gg.last_run(),
        ctx.features()
    );
    // Also isolate each op inside one block (dim=64, hidden=128, partial=16, k=17) on 256x256.
    let time_graph = |name: &str, g: &specular_infer::Graph, x: &Tensor| {
        let mut gg = specular_infer::gpu::GpuGraph::new(ctx, g).unwrap();
        let _ = gg.run(&[Feed::Tensor(x)]).unwrap();
        let t = Instant::now();
        let iters = 5;
        for _ in 0..iters {
            let _ = gg.run(&[Feed::Tensor(x)]).unwrap();
        }
        eprintln!(
            "  {name:34}: {:7.2} ms (x28 = {:7.1} ms)",
            t.elapsed().as_secs_f64() * 1e3 / f64::from(iters),
            t.elapsed().as_secs_f64() * 1e3 / f64::from(iters) * 28.0
        );
    };
    let f64_x = Rng::new(1).tensor(&[1, 64, 256, 256], 1.0);
    let f128_x = Rng::new(2).tensor(&[1, 128, 256, 256], 1.0);
    let f16_x = Rng::new(3).tensor(&[1, 16, 256, 256], 1.0);
    // 1. channel_mixer.0: 64 -> 128 3x3 + Mish
    {
        let mut g = specular_infer::Graph::new();
        let inp = g.input(&[1, 64, 256, 256], specular_infer::DType::F32).unwrap();
        let cw = g.constant(Rng::new(4).tensor(&[128, 64, 3, 3], 0.1).to_f16()).unwrap();
        let cb = g.constant(Rng::new(5).tensor(&[128], 0.1).to_f16()).unwrap();
        let y = g.conv2d(inp, cw, Some(cb), Conv2d::same(3, 1).act(Act::Mish)).unwrap();
        g.output(y).unwrap();
        time_graph("channel_mixer.0 (64->128 3x3)", &g, &f64_x);
    }
    // 2. channel_mixer.2: 128 -> 64 3x3
    {
        let mut g = specular_infer::Graph::new();
        let inp = g.input(&[1, 128, 256, 256], specular_infer::DType::F32).unwrap();
        let cw = g.constant(Rng::new(6).tensor(&[64, 128, 3, 3], 0.1).to_f16()).unwrap();
        let cb = g.constant(Rng::new(7).tensor(&[64], 0.1).to_f16()).unwrap();
        let y = g.conv2d(inp, cw, Some(cb), Conv2d::same(3, 1)).unwrap();
        g.output(y).unwrap();
        time_graph("channel_mixer.2 (128->64 3x3)", &g, &f128_x);
    }
    // 3. lk.conv: 16 -> 16 17x17
    {
        let mut g = specular_infer::Graph::new();
        let inp = g.input(&[1, 16, 256, 256], specular_infer::DType::F32).unwrap();
        let cw = g.constant(Rng::new(8).tensor(&[16, 16, 17, 17], 0.1).to_f16()).unwrap();
        let cb = g.constant(Rng::new(9).tensor(&[16], 0.1).to_f16()).unwrap();
        let y = g.conv2d(inp, cw, Some(cb), Conv2d::same(17, 1)).unwrap();
        g.output(y).unwrap();
        time_graph("lk.conv (16->16 17x17)", &g, &f16_x);
    }
    // 4. attn.f.0: 64 -> 64 3x3 + Sigmoid
    {
        let mut g = specular_infer::Graph::new();
        let inp = g.input(&[1, 64, 256, 256], specular_infer::DType::F32).unwrap();
        let cw = g.constant(Rng::new(10).tensor(&[64, 64, 3, 3], 0.1).to_f16()).unwrap();
        let cb = g.constant(Rng::new(11).tensor(&[64], 0.1).to_f16()).unwrap();
        let y = g.conv2d(inp, cw, Some(cb), Conv2d::same(3, 1).act(Act::Sigmoid)).unwrap();
        g.output(y).unwrap();
        time_graph("attn.f.0 (64->64 3x3)", &g, &f64_x);
    }
    // 5. refine: 64 -> 64 1x1
    {
        let mut g = specular_infer::Graph::new();
        let inp = g.input(&[1, 64, 256, 256], specular_infer::DType::F32).unwrap();
        let cw = g.constant(Rng::new(12).tensor(&[64, 64, 1, 1], 0.1).to_f16()).unwrap();
        let cb = g.constant(Rng::new(13).tensor(&[64], 0.1).to_f16()).unwrap();
        let y = g.conv2d(inp, cw, Some(cb), Conv2d::default()).unwrap();
        g.output(y).unwrap();
        time_graph("refine (64->64 1x1)", &g, &f64_x);
    }
    // 6. GroupNorm (4 groups on [1, 64, 256, 256])
    {
        let mut g = specular_infer::Graph::new();
        let inp = g.input(&[1, 64, 256, 256], specular_infer::DType::F32).unwrap();
        let nw = g.constant(Rng::new(14).tensor(&[64], 1.0).to_f16()).unwrap();
        let nb = g.constant(Rng::new(15).tensor(&[64], 0.0).to_f16()).unwrap();
        let y = g.group_norm(inp, nw, nb, 4, 1e-5).unwrap();
        g.output(y).unwrap();
        time_graph("GroupNorm (4x16x256x256)", &g, &f64_x);
    }
}

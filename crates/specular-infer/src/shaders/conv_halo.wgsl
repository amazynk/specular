// Spatial-halo 2D convolution for small-channel, large-kernel layers (such as RealPLKSR's
// 16->16 17x17 partial large kernel): caches the (16+K-1) x (32+K-1) input patch of each
// input channel once in workgroup memory instead of re-reading every input pixel K*K times
// through implicit im2col.
// Each (16, 16, 1) workgroup computes a 16 x 32 spatial tile of all 16 output channels
// (2 horizontal pixels per thread -> 2x weight reuse, 32 accumulator floats in registers).
// P: og(0), pix(1), K_gemm(2), g(3), c(4), h(5), w(6), kh(7), kw(8), ow(9),
//    sy(10), sx(11), py(12), px(13), dy(14), dx(15), cg(16), oh(17), o(18), _, act(20).
const TH: u32 = 16u;
const TW: u32 = 32u;
const PH: u32 = TH + CONV_K - 1u;
const PW: u32 = TW + CONV_K - 1u;
const KK: u32 = CONV_K * CONV_K;

var<workgroup> tile: array<f32, PH * PW>;

@compute @workgroup_size(16, 16, 1)
fn main(@builtin(workgroup_id) wid: vec3<u32>, @builtin(local_invocation_id) lid: vec3<u32>,
        @builtin(local_invocation_index) li: u32) {
    let n_img = wid.z;
    let c_in = pu(4u);
    let h = pu(5u);
    let w = pu(6u);
    let ow = pu(9u);
    let py = i32(pu(12u));
    let px = i32(pu(13u));
    let oh = pu(17u);

    let y0 = wid.y * TH;
    let x0 = wid.x * TW;
    let oy = y0 + lid.y;
    let ox0 = x0 + lid.x;
    let ox1 = ox0 + 16u;

    var a0 = vec4<f32>(0.0);
    var a1 = vec4<f32>(0.0);
    var a2 = vec4<f32>(0.0);
    var a3 = vec4<f32>(0.0);
    var b0 = vec4<f32>(0.0);
    var b1 = vec4<f32>(0.0);
    var b2 = vec4<f32>(0.0);
    var b3 = vec4<f32>(0.0);

    let w_stride_o = c_in * KK;
    let total_patch = PH * PW;
    let hw = h * w;
    let img_base = n_img * c_in * hw;

    for (var ci = 0u; ci < c_in; ci++) {
        let ch_base = img_base + ci * hw;
        for (var p = li; p < total_patch; p += 256u) {
            let py_l = p / PW;
            let px_l = p % PW;
            let iy = i32(y0 + py_l) - py;
            let ix = i32(x0 + px_l) - px;
            var v = 0.0;
            if (iy >= 0 && iy < i32(h) && ix >= 0 && ix < i32(w)) {
                v = ld0(ch_base + u32(iy) * w + u32(ix));
            }
            tile[p] = v;
        }
        workgroupBarrier();

        let w_ci = ci * KK;
        for (var ky = 0u; ky < CONV_K; ky++) {
            let p_row = (lid.y + ky) * PW + lid.x;
            let w_ky = w_ci + ky * CONV_K;
            for (var kx = 0u; kx < CONV_K; kx++) {
                let x_a = tile[p_row + kx];
                let x_b = tile[p_row + kx + 16u];
                let wk = w_ky + kx;
                let w0 = vec4<f32>(
                    ld1(wk),
                    ld1(w_stride_o + wk),
                    ld1(2u * w_stride_o + wk),
                    ld1(3u * w_stride_o + wk),
                );
                let w1 = vec4<f32>(
                    ld1(4u * w_stride_o + wk),
                    ld1(5u * w_stride_o + wk),
                    ld1(6u * w_stride_o + wk),
                    ld1(7u * w_stride_o + wk),
                );
                let w2 = vec4<f32>(
                    ld1(8u * w_stride_o + wk),
                    ld1(9u * w_stride_o + wk),
                    ld1(10u * w_stride_o + wk),
                    ld1(11u * w_stride_o + wk),
                );
                let w3 = vec4<f32>(
                    ld1(12u * w_stride_o + wk),
                    ld1(13u * w_stride_o + wk),
                    ld1(14u * w_stride_o + wk),
                    ld1(15u * w_stride_o + wk),
                );
                a0 = fma(vec4<f32>(x_a), w0, a0);
                a1 = fma(vec4<f32>(x_a), w1, a1);
                a2 = fma(vec4<f32>(x_a), w2, a2);
                a3 = fma(vec4<f32>(x_a), w3, a3);
                b0 = fma(vec4<f32>(x_b), w0, b0);
                b1 = fma(vec4<f32>(x_b), w1, b1);
                b2 = fma(vec4<f32>(x_b), w2, b2);
                b3 = fma(vec4<f32>(x_b), w3, b3);
            }
        }
        workgroupBarrier();
    }

    if (oy >= oh) {
        return;
    }
    if (ox0 < ow) {
        let p = oy * ow + ox0;
        store_c(n_img, 0u, 0u, p, a0.x);
        store_c(n_img, 0u, 1u, p, a0.y);
        store_c(n_img, 0u, 2u, p, a0.z);
        store_c(n_img, 0u, 3u, p, a0.w);
        store_c(n_img, 0u, 4u, p, a1.x);
        store_c(n_img, 0u, 5u, p, a1.y);
        store_c(n_img, 0u, 6u, p, a1.z);
        store_c(n_img, 0u, 7u, p, a1.w);
        store_c(n_img, 0u, 8u, p, a2.x);
        store_c(n_img, 0u, 9u, p, a2.y);
        store_c(n_img, 0u, 10u, p, a2.z);
        store_c(n_img, 0u, 11u, p, a2.w);
        store_c(n_img, 0u, 12u, p, a3.x);
        store_c(n_img, 0u, 13u, p, a3.y);
        store_c(n_img, 0u, 14u, p, a3.z);
        store_c(n_img, 0u, 15u, p, a3.w);
    }
    if (ox1 < ow) {
        let p = oy * ow + ox1;
        store_c(n_img, 0u, 0u, p, b0.x);
        store_c(n_img, 0u, 1u, p, b0.y);
        store_c(n_img, 0u, 2u, p, b0.z);
        store_c(n_img, 0u, 3u, p, b0.w);
        store_c(n_img, 0u, 4u, p, b1.x);
        store_c(n_img, 0u, 5u, p, b1.y);
        store_c(n_img, 0u, 6u, p, b1.z);
        store_c(n_img, 0u, 7u, p, b1.w);
        store_c(n_img, 0u, 8u, p, b2.x);
        store_c(n_img, 0u, 9u, p, b2.y);
        store_c(n_img, 0u, 10u, p, b2.z);
        store_c(n_img, 0u, 11u, p, b2.w);
        store_c(n_img, 0u, 12u, p, b3.x);
        store_c(n_img, 0u, 13u, p, b3.y);
        store_c(n_img, 0u, 14u, p, b3.z);
        store_c(n_img, 0u, 15u, p, b3.w);
    }
}

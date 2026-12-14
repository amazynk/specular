// Unrolled 8x8 (or 4x8 for small M) tiled GEMM for B_VEC && B_NMAJOR convolutions and matmuls.
// Every accumulator lives in a named register (no dynamically indexed local arrays, which
// Naga/Metal spill to thread-private memory), and Bs is array<vec4<f32>> (safe on Apple Metal
// because every thread writes a complete vec4 in B_VEC && B_NMAJOR mode).
// TM x 128 tile per (16, TM / RM, 1) workgroup; K in steps of 16.
const TN: u32 = 128u;
const TN4: u32 = 32u;
const TK: u32 = 16u;
const NT: u32 = 16u * (TM / RM);

// As stays scalar (transposed writes across threads); Bs is vec4 (whole-vec4 writes only).
var<workgroup> As: array<f32, TK * TM>;
var<workgroup> Bs: array<vec4<f32>, TK * TN4>;

fn put_a(i: u32, c: u32, v: f32) {
    As[4u * i + c] = v;
}

fn get_a(i: u32) -> vec4<f32> {
    return vec4<f32>(As[4u * i], As[4u * i + 1u], As[4u * i + 2u], As[4u * i + 3u]);
}

fn store_row(z1: u32, z2: u32, m: u32, n0: u32, v: vec4<f32>, M: u32, N: u32) {
    if (m >= M) {
        return;
    }
    if (n0 + 3u < N) {
        store_c(z1, z2, m, n0, v.x);
        store_c(z1, z2, m, n0 + 1u, v.y);
        store_c(z1, z2, m, n0 + 2u, v.z);
        store_c(z1, z2, m, n0 + 3u, v.w);
    } else {
        for (var j = 0u; j < 4u; j++) {
            let n = n0 + j;
            if (n < N) {
                store_c(z1, z2, m, n, v[j]);
            }
        }
    }
}

@compute @workgroup_size(16, TM / RM, 1)
fn main(@builtin(workgroup_id) wid: vec3<u32>, @builtin(local_invocation_id) lid: vec3<u32>,
        @builtin(local_invocation_index) li: u32) {
    let M = pu(0u);
    let N = pu(1u);
    let K = pu(2u);
    let nb2 = pu(3u);
    let z1 = wid.z / nb2;
    let z2 = wid.z % nb2;
    let m0 = (wid.y + pu(23u)) * TM;
    let n0 = wid.x * TN;

    var c0a = vec4<f32>(0.0);
    var c0b = vec4<f32>(0.0);
    var c1a = vec4<f32>(0.0);
    var c1b = vec4<f32>(0.0);
    var c2a = vec4<f32>(0.0);
    var c2b = vec4<f32>(0.0);
    var c3a = vec4<f32>(0.0);
    var c3b = vec4<f32>(0.0);
    var c4a = vec4<f32>(0.0);
    var c4b = vec4<f32>(0.0);
    var c5a = vec4<f32>(0.0);
    var c5b = vec4<f32>(0.0);
    var c6a = vec4<f32>(0.0);
    var c6b = vec4<f32>(0.0);
    var c7a = vec4<f32>(0.0);
    var c7b = vec4<f32>(0.0);

    for (var k0 = 0u; k0 < K; k0 += TK) {
        if (A_VEC) {
            for (var r = 0u; r < TM * TK / 4u / NT; r++) {
                let e = li + r * NT;
                let mm = e / 4u;
                let kq = 4u * (e % 4u);
                var av = vec4<f32>(0.0);
                if (m0 + mm < M && k0 + kq < K) {
                    av = load_a4(z1, z2, m0 + mm, k0 + kq);
                }
                put_a(kq * (TM / 4u) + mm / 4u, mm % 4u, av.x);
                put_a((kq + 1u) * (TM / 4u) + mm / 4u, mm % 4u, av.y);
                put_a((kq + 2u) * (TM / 4u) + mm / 4u, mm % 4u, av.z);
                put_a((kq + 3u) * (TM / 4u) + mm / 4u, mm % 4u, av.w);
            }
        } else {
            for (var r = 0u; r < TM * TK / NT; r++) {
                let e = li + r * NT;
                let ka = e % TK;
                let mm = e / TK;
                var av = 0.0;
                if (m0 + mm < M && k0 + ka < K) {
                    av = load_a(z1, z2, m0 + mm, k0 + ka);
                }
                put_a(ka * (TM / 4u) + mm / 4u, mm % 4u, av);
            }
        }
        for (var r = 0u; r < TK * TN4 / NT; r++) {
            let e = li + r * NT;
            let kb = e / TN4;
            let nq = e % TN4;
            var bv = vec4<f32>(0.0);
            if (n0 + 4u * nq < N && k0 + kb < K) {
                bv = load_b4(z1, z2, k0 + kb, n0 + 4u * nq);
            }
            Bs[kb * TN4 + nq] = bv;
        }
        workgroupBarrier();
        for (var kk = 0u; kk < TK; kk++) {
            let ba = Bs[kk * TN4 + lid.x];
            let bb = Bs[kk * TN4 + lid.x + 16u];
            let a0 = get_a(kk * (TM / 4u) + lid.y * (RM / 4u));
            c0a = fma(vec4<f32>(a0.x), ba, c0a);
            c0b = fma(vec4<f32>(a0.x), bb, c0b);
            c1a = fma(vec4<f32>(a0.y), ba, c1a);
            c1b = fma(vec4<f32>(a0.y), bb, c1b);
            c2a = fma(vec4<f32>(a0.z), ba, c2a);
            c2b = fma(vec4<f32>(a0.z), bb, c2b);
            c3a = fma(vec4<f32>(a0.w), ba, c3a);
            c3b = fma(vec4<f32>(a0.w), bb, c3b);
            if (RM == 8u) {
                let a1 = get_a(kk * (TM / 4u) + lid.y * 2u + 1u);
                c4a = fma(vec4<f32>(a1.x), ba, c4a);
                c4b = fma(vec4<f32>(a1.x), bb, c4b);
                c5a = fma(vec4<f32>(a1.y), ba, c5a);
                c5b = fma(vec4<f32>(a1.y), bb, c5b);
                c6a = fma(vec4<f32>(a1.z), ba, c6a);
                c6b = fma(vec4<f32>(a1.z), bb, c6b);
                c7a = fma(vec4<f32>(a1.w), ba, c7a);
                c7b = fma(vec4<f32>(a1.w), bb, c7b);
            }
        }
        workgroupBarrier();
    }

    let m = m0 + RM * lid.y;
    let na = n0 + 4u * lid.x;
    let nb = n0 + 4u * (lid.x + 16u);
    store_row(z1, z2, m, na, c0a, M, N);
    store_row(z1, z2, m, nb, c0b, M, N);
    store_row(z1, z2, m + 1u, na, c1a, M, N);
    store_row(z1, z2, m + 1u, nb, c1b, M, N);
    store_row(z1, z2, m + 2u, na, c2a, M, N);
    store_row(z1, z2, m + 2u, nb, c2b, M, N);
    store_row(z1, z2, m + 3u, na, c3a, M, N);
    store_row(z1, z2, m + 3u, nb, c3b, M, N);
    if (RM == 8u) {
        store_row(z1, z2, m + 4u, na, c4a, M, N);
        store_row(z1, z2, m + 4u, nb, c4b, M, N);
        store_row(z1, z2, m + 5u, na, c5a, M, N);
        store_row(z1, z2, m + 5u, nb, c5b, M, N);
        store_row(z1, z2, m + 6u, na, c6a, M, N);
        store_row(z1, z2, m + 6u, nb, c6b, M, N);
        store_row(z1, z2, m + 7u, na, c7a, M, N);
        store_row(z1, z2, m + 7u, nb, c7b, M, N);
    }
}

// Pass 2 of parallel GroupNorm: merges each row's per-chunk (count, mean, M2) triples with
// Chan's parallel variance formula into (mean, inv_std). One thread per group row.
// P: rows, chunks, eps (f32 bits).
@compute @workgroup_size(256)
fn main(@builtin(workgroup_id) wid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>,
        @builtin(local_invocation_index) li: u32) {
    let row = gidx(wid, nwg, li);
    if (row >= pu(0u)) {
        return;
    }
    let chunks = pu(1u);
    let eps = pf(2u);
    var n = 0.0;
    var mean = 0.0;
    var m2 = 0.0;
    for (var c = 0u; c < chunks; c++) {
        let off = (row * chunks + c) * 3u;
        let nb = ld0(off);
        if (nb > 0.0) {
            let mb = ld0(off + 1u);
            let m2b = ld0(off + 2u);
            let tot = n + nb;
            let delta = mb - mean;
            mean = mean + delta * (nb / tot);
            m2 = m2 + m2b + delta * delta * (n * nb / tot);
            n = tot;
        }
    }
    let inv = 1.0 / sqrt(m2 / max(n, 1.0) + eps);
    dst[row * 2u] = mean;
    dst[row * 2u + 1u] = inv;
}

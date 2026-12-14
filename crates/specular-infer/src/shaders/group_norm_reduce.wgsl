// Pass 1 of parallel GroupNorm: each workgroup reduces one contiguous chunk of one group
// row into (count, mean, M2) using two passes over its L1/L2-resident slice so Chan's
// parallel merge stays numerically stable.
// P: total_workgroups (rows * chunks), d (elements per group), chunks.
@compute @workgroup_size(RW)
fn main(@builtin(workgroup_id) wid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>,
        @builtin(local_invocation_index) li: u32) {
    let wg = growid(wid, nwg);
    if (wg >= pu(0u)) {
        return;
    }
    let d = pu(1u);
    let chunks = pu(2u);
    let row = wg / chunks;
    let chunk = wg % chunks;
    let span = (d + chunks - 1u) / chunks;
    let lo = min(chunk * span, d);
    let hi = min(lo + span, d);
    let len = hi - lo;
    if (len == 0u) {
        if (li == 0u) {
            dst[wg * 3u] = 0.0;
            dst[wg * 3u + 1u] = 0.0;
            dst[wg * 3u + 2u] = 0.0;
        }
        return;
    }
    let base = row * d;
    var s = 0.0;
    for (var j = lo + li; j < hi; j += RW) {
        s += ld0(base + j);
    }
    let mean = wg_sum(s, li) / f32(len);
    var m2 = 0.0;
    for (var j = lo + li; j < hi; j += RW) {
        let c = ld0(base + j) - mean;
        m2 += c * c;
    }
    let total_m2 = wg_sum(m2, li);
    if (li == 0u) {
        dst[wg * 3u] = f32(len);
        dst[wg * 3u + 1u] = mean;
        dst[wg * 3u + 2u] = total_m2;
    }
}

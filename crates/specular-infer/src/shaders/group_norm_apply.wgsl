// Pass 3 of parallel GroupNorm: normalises every element in parallel using precomputed
// (mean, inv_std) per group row.
// P: n_out, d (elements per group), hw (H*W), c_total (total channels).
// in0 x, in1 gamma [C], in2 beta [C], in3 stats [rows * 2].
@compute @workgroup_size(256)
fn main(@builtin(workgroup_id) wid: vec3<u32>, @builtin(num_workgroups) nwg: vec3<u32>,
        @builtin(local_invocation_index) li: u32) {
    let i = gidx(wid, nwg, li);
    if (i >= pu(0u)) {
        return;
    }
    let row = i / pu(1u);
    let ch = (i / pu(2u)) % pu(3u);
    let mean = ld3(row * 2u);
    let inv = ld3(row * 2u + 1u);
    dst[i] = (ld0(i) - mean) * inv * ld1(ch) + ld2(ch);
}

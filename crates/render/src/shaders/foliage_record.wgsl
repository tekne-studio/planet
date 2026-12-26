// The plants, by plots of a few that stand together: a plot is one instance,
// and each of its quads reads the record of one plant, so any number of
// patches is one draw.
@group(1) @binding(1) var records: texture_2d<u32>;

struct Plant {
    root: vec3<f32>,
    scale: f32,
    forward: vec3<f32>,
    tint: f32,
    kind: u32,
    dense: f32,
    slope: vec2<f32>,
    // Where in the view it is not drawn at all.
    stands: bool,
}
const QUAD: array<vec2<f32>, 4> = array(
    vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0));
const NOWHERE: vec4<f32> = vec4<f32>(0.0, 0.0, -1.0, 1.0);

fn planted(vertex: u32, plot: Plot) -> Plant {
    let own = vertex / 4u;
    let at = vec2<i32>(i32(plot.held.x % PLOTS_ACROSS * PLOT + own) * 2, i32(plot.held.x / PLOTS_ACROSS));
    let first = textureLoad(records, at, 0);
    let second = textureLoad(records, at + vec2<i32>(1, 0), 0);
    let facing = vec4<f32>(unpack2x16snorm(second.x), unpack2x16snorm(second.y));
    let kind = second.z & 255u;
    let bytes = vec4<f32>(vec4<u32>(second.z >> 8u, second.z >> 16u, second.z >> 24u, second.w) & vec4<u32>(255u));
    let shown = select((bytes.w < foliage.reach.w * 255.0), foliage.shown.x > 0.5, kind < TREES);
    return Plant(
        plot.center + bitcast<vec3<f32>>(first.xyz),
        bitcast<f32>(first.w),
        facing.xyz,
        facing.w,
        kind,
        bytes.x / 255.0,
        bytes.yz / 64.0 - 2.0,
        own < plot.held.y && shown);
}

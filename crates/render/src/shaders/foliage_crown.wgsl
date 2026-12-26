// A crown seen from over it, as a soft disc of its size: what it takes of
// the sky from what stands beneath. rgb: what the crowns leave open, each
// taking its own share; a: how high the crown stands, from the eye.
struct Varying {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) high: f32,
    @location(2) @interpolate(flat) share: f32,
}
@vertex
fn vs(@builtin(vertex_index) index: u32, plot: Plot) -> Varying {
    let plant = planted(index, plot);
    let k = foliage.kinds[plant.kind];
    let root = plant.root;
    let s = plant.scale;
    let own = k.w * k.y * s * 1.2 + 0.8;
    let wide = max(own, 3.0 * CANOPY_M[LAYER] / CANOPY_SIZE);
    let up = cross(view.canopy_v.xyz, view.canopy_u.xyz);
    let corner = QUAD[index % 4u];
    var out: Varying;
    out.uv = corner;
    out.high = dot(root, up) + k.x * s;
    out.share = 0.52 * own * own / (wide * wide) * left_at(plant.kind, length(root));
    let at = vec2<f32>(dot(root, view.canopy_u.xyz), dot(root, view.canopy_v.xyz)) + corner * wide;
    out.clip = vec4<f32>(at / CANOPY_M[LAYER], 0.5, 1.0);
    if !plant.stands { out.clip = NOWHERE; }
    return out;
}
@fragment
fn fs(in: Varying) -> @location(0) vec4<f32> {
    let r = length(in.uv);
    if r > 1.0 { discard; }
    return vec4<f32>(vec3<f32>(in.share * (1.0 - smoothstep(0.35, 1.0, r))), in.high);
}

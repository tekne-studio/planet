// A plant by its nearest picture alone: where its crown is a few pixels, and
// as the sun sees it, which is what it casts.

fn lod_of(q: vec2<f32>) -> f32 {
    return max(log2(max(max(length(dpdx(q)), length(dpdy(q))) * size_of(), 1e-6)), 0.0);
}

struct Varying {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) what: vec2<u32>, // picture, kind
    @location(2) @interpolate(flat) more: vec4<f32>, // tint, dense, rise
    @location(3) relative: vec3<f32>,
    @location(4) @interpolate(flat) x: vec3<f32>,
    @location(5) @interpolate(flat) up: vec3<f32>,
    // Towards the eye by the tree's radius: in the sun's pass, in clip space.
    @location(6) @interpolate(flat) toward: vec4<f32>,
    @location(7) @interpolate(flat) air: vec2<f32>,
}

@vertex
fn vs(@builtin(vertex_index) index: u32, plot: Plot) -> Varying {
    var out: Varying;
    out.clip = NOWHERE;
    let plant = planted(index, plot);
    let root = plant.root;
    let scale = plant.scale;
    let kind = plant.kind;
    if !plant.stands { return out; }
    let d = length(root);
    if !CASTING && (d <= foliage.rings.w || left_at(kind, d) <= 0.0) { return out; }
    // Near, the tree itself casts.
    if CASTING && left_at(kind, d) < 0.5 { return out; }
    if CASTING && d < CAST_WHOLE_M && view.foliage.w > 0.5 { return out; }
    let k = foliage.kinds[kind];
    let s = stood(root, plant.forward);
    let at = root + s.up * k.x * scale + (s.x * s.lean.x + s.z * s.lean.y) * k.x * scale;
    var to = -normalize(at);
    if CASTING { to = view.sun.xyz; }
    let own = vec3<f32>(dot(to, s.x), max(dot(to, s.up), 0.0), dot(to, s.z));
    let node = clamp(floor(node_of(own, grid_of(kind)) + 0.5), vec2<f32>(0.0), vec2<f32>(grid_of(kind) - 1.0));
    var r = cross(s.up, to);
    r = select(s.z, normalize(r), dot(r, r) > 1e-6);
    let u = cross(to, r);
    let corner = QUAD[index % 4u];
    let place = at + (r * corner.x + u * corner.y) * k.y * scale;
    out.uv = corner;
    out.what = vec2<u32>(picture_of(kind, node), kind);
    out.more = vec4<f32>(plant.tint, plant.dense, dot(u, s.up), own.y);
    out.relative = place;
    out.x = s.x;
    out.up = s.up;
    out.clip = view.clip_from_relative * vec4<f32>(place, 1.0);
    if CASTING {
        out.toward = view.clip_from_relative * vec4<f32>(to * k.y * scale, 0.0);
    } else {
        out.toward = vec4<f32>(to * k.y * scale, left_at(kind, d));
        let near = view.clip_from_relative * vec4<f32>(place + to * k.y * scale * 0.6, 1.0);
        out.clip.z = near.z / near.w * out.clip.w;
        out.air = air_at(root);
    }
    return out;
}

@fragment
fn fs(in: Varying) -> @location(0) vec4<f32> {
    let q = vec2<f32>(in.uv.x, -in.uv.y) * 0.5 + 0.5;
    let lod = lod_of(q);
    let cell = cell_of(in.what.x);
    let a = look_a(cell, q, lod);
    if a.a < 0.5 || grain(in.clip.xy) >= in.toward.w { discard; }
    let b = look_b(cell, q, lod);
    let k = foliage.kinds[in.what.y];
    let own = a.rgb * 2.0 - 1.0;
    let n = normalize(in.x * own.x + in.up * own.y + cross(in.x, in.up) * own.z);
    let deep = b.a * 2.0 - 1.0;
    let height = clamp(((in.uv.y * in.more.z + deep * in.more.w) * k.y + k.x) / k.z, 0.0, 1.0);
    let place = in.relative + in.toward.xyz * deep;
    let mid = mixed(in.what.y, b.x - 0.5, b.y, in.more.x);
    let c = painted(mid, n, in.up, (b.z - 0.15) / 0.7, height, in.more.y, place, crown_sun(place), in.air.x, in.air.y);
    let distance = length(place);
    return vec4<f32>(through_medium(c, place / distance, distance), 1.0);
}

@fragment
fn fs_shadow(in: Varying) -> @builtin(frag_depth) f32 {
    let q = vec2<f32>(in.uv.x, -in.uv.y) * 0.5 + 0.5;
    let lod = lod_of(q);
    let cell = cell_of(in.what.x);
    if look_a(cell, q, lod).a < 0.5 { discard; }
    return in.clip.z + in.toward.z * (look_b(cell, q, lod).a * 2.0 - 1.0);
}

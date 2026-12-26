// A plant by the three of its pictures nearest the way it is seen, taken from
// a half sphere of ways about its own up. EXACT: drawn by the plant it takes
// over from, each pixel at its true depth.

struct Varying {
    @builtin(position) clip: vec4<f32>,
    @location(0) p0: vec4<f32>,
    @location(1) p1: vec4<f32>,
    @location(2) p2: vec4<f32>,
    @location(3) deep: vec4<f32>,                    // w: span
    @location(4) slant: vec4<f32>,                   // w: ease
    @location(5) @interpolate(flat) rises: vec4<f32>,
    @location(6) @interpolate(flat) rise: vec2<f32>,
    @location(7) @interpolate(flat) pictures: vec4<u32>, // w: kind
    @location(8) @interpolate(flat) weight: vec4<f32>, // w: here
    @location(9) @interpolate(flat) more: vec4<f32>,   // tint, dense, scale
    @location(10) relative: vec4<f32>, // w: how the ground rises there
    @location(11) @interpolate(flat) x: vec3<f32>,
    @location(12) @interpolate(flat) up: vec3<f32>,
    @location(13) @interpolate(flat) air: vec2<f32>,  // the day, the clouds
}

const SHARP: f32 = 0.2;
const STEEPEST: f32 = 0.1;

@vertex
fn vs(@builtin(vertex_index) index: u32, plot: Plot) -> Varying {
    var out: Varying;
    out.clip = NOWHERE;
    let plant = planted(index, plot);
    let root = plant.root;
    let scale = plant.scale;
    let d = length(root);
    let fade = turned(plot, index / 4u);
    let going = left_at(plant.kind, d);
    let ring = select(vec2<f32>(foliage.rings.z, foliage.rings.w), vec2<f32>(0.0, foliage.rings.z), EXACT);
    if !plant.stands || fade * going <= 0.0 || d <= ring.x || d > ring.y { return out; }
    let kind = plant.kind;
    let k = foliage.kinds[kind];
    let s = stood(root, plant.forward);
    let axes = mat3x3<f32>(s.x, s.up, s.z);
    // Into the tree's own space, upright: the wind's lean is a shear, so a
    // ray stays a ray.
    var eye = -root * axes;
    eye = vec3<f32>(eye.x - s.lean.x * eye.y, eye.y, eye.z - s.lean.y * eye.y) / scale;
    let middle = vec3<f32>(0.0, k.x, 0.0);
    var way = normalize(eye - middle);
    way = normalize(vec3<f32>(way.x, max(way.y, 0.004), way.z) + vec3<f32>(1e-5, 0.0, 0.0));
    let r = right_of(way);
    let u = cross(way, r);
    var corner = QUAD[index % 4u];
    let slope = plant.slope;
    corner *= min(vec2<f32>(k.w, k.w * way.y + (k.z * 0.5 + 0.15 + 0.9 * length(slope)) / k.y * u.y) + 0.03, vec2<f32>(1.0));
    let p = (r * corner.x + u * corner.y) * 1.04;
    // The pictures begin at the level: from below, a ray that climbs steeper
    // than they can answer would tear the crown, so it is held to that.
    let flat_away = length(eye.xz);
    let ray = normalize(p * k.y + middle - vec3<f32>(eye.x, max(eye.y, k.x - STEEPEST * flat_away), eye.z));
    let g = node_of(way, grid_of(kind));
    let cell = min(floor(g), vec2<f32>(grid_of(kind) - 2.0));
    let f = g - cell;
    let low = f.x > f.y;
    let nodes = array<vec2<f32>, 3>(cell, cell + select(vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), low), cell + 1.0);
    var weight = select(vec3<f32>(1.0 - f.y, f.y - f.x, f.x), vec3<f32>(1.0 - f.x, f.x - f.y, f.y), low);
    weight = max(weight - SHARP, vec3<f32>(0.0));
    weight /= weight.x + weight.y + weight.z;
    var o: array<vec4<f32>, 3>;
    var h: vec3<f32>;
    var slant: vec3<f32>;
    var rise: array<vec2<f32>, 3>;
    for (var i = 0; i < 3; i++) {
        let n = facing_of(nodes[i], grid_of(kind));
        let a = right_of(n);
        let b = cross(n, a);
        let into = min(dot(ray, n), -0.2);
        o[i] = vec4<f32>(dot(p, a), dot(p, b), vec2<f32>(dot(ray, a), dot(ray, b)) / into);
        h[i] = dot(p, n);
        slant[i] = 1.0 / into;
        rise[i] = vec2<f32>(b.y, n.y);
        out.pictures[i] = picture_of(kind, nodes[i]);
    }
    out.p0 = o[0]; out.p1 = o[1]; out.p2 = o[2];
    out.rises = vec4<f32>(rise[0], rise[1]);
    out.rise = rise[2];
    out.pictures.w = kind;
    out.weight = vec4<f32>(weight, fade * going);
    out.more = vec4<f32>(plant.tint, plant.dense, scale, 0.0);
    out.x = s.x;
    out.air = vec2<f32>(sunlight(root), cloud_shadow(root));
    out.up = s.up;
    var w = (p * k.y + middle) * scale;
    w.x += s.lean.x * w.y;
    w.z += s.lean.y * w.y;
    let place = root + axes * w;
    out.relative = vec4<f32>(place, dot(slope, r.xz) * corner.x * 1.04 * k.y);
    out.clip = view.clip_from_relative * vec4<f32>(place, 1.0);
    let away = length(place);
    let near = view.clip_from_relative * vec4<f32>(place * (1.0 - k.y * scale * select(0.6, 1.02, EXACT) / away), 1.0);
    if near.w > 0.0 { out.clip.z = near.z / near.w * out.clip.w; }
    out.deep = vec4<f32>(h, k.y * scale / away);
    out.slant = vec4<f32>(slant, clamp((d - foliage.rings.y) / (ring.y - foliage.rings.y), 0.0, 1.0));
    return out;
}

struct Drawn { color: vec4<f32>, depth: f32 }

fn drawn(in: Varying) -> Drawn {
    let size = size_of();
    let texels = max(length(dpdx(in.p0.xy)), length(dpdy(in.p0.xy))) * 0.5 * size;
    let lod = log2(max(texels, 1.0));
    if grain(in.clip.xy) >= in.weight.w { discard; }
    // A foot on a slope: the picture's was taken on the level, and is read
    // where this one's would stand there.
    let k = foliage.kinds[in.pictures.w];
    let rises = array<vec2<f32>, 3>(in.rises.xy, in.rises.zw, in.rise);
    let stands = (in.p0.y * in.rises.x + in.deep.x * in.rises.y) * k.y + k.x;
    let sunk = in.relative.w * (1.0 - smoothstep(TRUNK_M.x, TRUNK_M.y, stands - in.relative.w)) / k.y;
    let points = array<vec4<f32>, 3>(in.p0, in.p1, in.p2);
    var a = vec4<f32>(0.0);
    var b = vec4<f32>(0.0);
    var deep = 0.0;
    var high = 0.0;
    for (var i = 0; i < 3; i++) {
        let weight = in.weight[i];
        if weight <= 0.0 { continue; }
        let cell = cell_of(in.pictures[i]);
        let rise = rises[i];
        let from_ = points[i].xy - vec2<f32>(0.0, sunk * rise.x);
        // Where the ray meets the plant in this picture, by steps of its
        // depth, coarse first, so the crown's edge is found where it stands.
        var z = 0.0;
        for (var step = 0; step < STEPS; step++) {
            let uv = from_ + points[i].zw * (z - in.deep[i]);
            let q = vec2<f32>(uv.x, -uv.y) * 0.5 + 0.5;
            let wide = max(lod, WIDTHS[step]);
            if look_a(cell, q, wide).a > 0.02 { z = look_b(cell, q, wide).a * 2.0 - 1.0; }
        }
        let uv = from_ + points[i].zw * (z - in.deep[i]);
        if any(abs(uv) > vec2<f32>(1.0)) { continue; }
        let q = vec2<f32>(uv.x, -uv.y) * 0.5 + 0.5;
        let seen = look_a(cell, q, lod);
        let cover = seen.a * weight;
        if cover == 0.0 { continue; }
        a += vec4<f32>(seen.rgb, 1.0) * cover;
        b += look_b(cell, q, lod) * cover;
        deep += (z - in.deep[i]) * in.slant[i] * cover;
        high += (uv.y * rise.x + z * rise.y) * cover;
    }
    // A clean edge while a texel is a pixel or more; its own share of the
    // pixel once it is less.
    let edge = clamp((a.a - 0.5) / max(fwidth(a.a), 1e-3) + 0.5, 0.0, 1.0);
    if a.a < 0.02 || mix(edge, a.a, smoothstep(1.0, 3.0, texels)) < 0.5 { discard; }
    b /= a.a;
    deep /= a.a;
    let own = a.rgb / a.a * 2.0 - 1.0;
    let n = normalize(in.x * own.x + in.up * own.y + cross(in.x, in.up) * own.z);
    let height = clamp((high / a.a * k.y + k.x) / k.z, 0.0, 1.0);
    let place = in.relative.xyz * (1.0 + deep * in.deep.w);
    let mid = mixed(in.pictures.w, b.x - 0.5, b.y, in.more.x);
    let c = painted(mid, n, in.up, (b.z - 0.15) / 0.7, height, in.more.y, place, crown_sun(place), in.air.x, in.air.y);
    let distance = length(place);
    let w = (1.0 + mix(deep, -0.6, in.slant.w) * in.deep.w) / in.clip.w;
    return Drawn(vec4<f32>(through_medium(c, place / distance, distance), 1.0), foliage.reach.z / w);
}
@fragment
fn fs(in: Varying) -> @location(0) vec4<f32> { return drawn(in).color; }

struct Placed { @location(0) color: vec4<f32>, @builtin(frag_depth) depth: f32 }
@fragment
fn fs_exact(in: Varying) -> Placed {
    let d = drawn(in);
    return Placed(d.color, d.depth);
}

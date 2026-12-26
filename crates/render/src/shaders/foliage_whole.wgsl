// A plant itself, stroke by stroke; and, by `vs_bake`, what its pictures keep:
// no light, only what light asks.

struct Vertex {
    @location(0) at: vec4<f32>,      // xyz: its place, a share of SPAN_M
    @location(1) corner: vec4<f32>,  // xy: from its stroke's middle, of LEAF_M
    @location(2) normal: vec4<f32>,
    @location(3) stroke: vec4<f32>,  // warm, wood, value, flutter
    @location(4) root: vec4<f32>,    // w: scale
    @location(5) forward: vec4<f32>, // w: tint
    @location(6) look: vec4<f32>,    // gone, dense, kind, slope; baked, the way and the grid
}
struct Varying {
    @builtin(position) clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) stroke: vec4<f32>,
    @location(2) relative: vec3<f32>,
    @location(3) more: vec4<f32>,    // tint, dense, height, gone
    @location(4) @interpolate(flat) kind: u32,
    @location(5) sun: f32,
}

@vertex
fn vs(in: Vertex) -> Varying {
    let s = stood(in.root.xyz, in.forward.xyz);
    let at = in.at.xyz * SPAN_M;
    let scale = in.root.w;
    let axes = mat3x3<f32>(s.x, s.up, s.z);
    // The slope: two whole numbers in one, 128 for level, 64 a metre a metre.
    let slope = vec2<f32>(floor(in.look.w / 256.0), in.look.w % 256.0) / 64.0 - 2.0;
    var p = footed(at, slope) * scale;
    p.x += s.lean.x * p.y;
    p.z += s.lean.y * p.y;
    var place = s.root + axes * p;
    var to_eye = -normalize(place);
    if CASTING { to_eye = view.sun.xyz; }
    let right = normalize(cross(s.up, to_eye));
    let above = cross(to_eye, right);
    let c = in.corner.xy * LEAF_M;
    var out: Varying;
    if !CASTING {
        out.sun = crown_sun(place + right * c.x * scale * 0.4);
    }
    place += (right * c.x + above * c.y) * scale;
    // The hearts are what the eye is not to see past: the sun finds its way
    // between the strokes.
    if CASTING && in.stroke.y < 0.5 && dot(c, c) == 0.0 { place = s.root; }
    let close = 1.0 - smoothstep(20.0, 60.0, length(s.root));
    let t = view.flags.y * TAU;
    place += close * in.stroke.w * 0.03 * (s.x * sin(t / 3.0 + at.x * 9.0) + s.up * sin(t / 2.0 + at.z * 7.0));
    out.relative = place;
    out.clip = view.clip_from_relative * vec4<f32>(place, 1.0);
    let hold = 1.0 - smoothstep(TRUNK_M.x, TRUNK_M.y, at.y);
    out.normal = axes * (in.normal.xyz - vec3<f32>(slope.x, 0.0, slope.y) * in.normal.y * hold);
    out.stroke = in.stroke;
    out.stroke.z += c.y * 0.22;
    out.kind = u32(in.look.z + 0.5);
    out.more = vec4<f32>(in.forward.w, in.look.y, at.y / foliage.kinds[out.kind].z, in.look.x);
    return out;
}

fn shown(in: Varying) -> vec4<f32> {
    let mid = mixed(in.kind, in.stroke.x, in.stroke.y, in.more.x);
    let up = surface_up(in.relative);
    let c = painted(mid, normalize(in.normal), up, in.stroke.z, in.more.z, in.more.y, in.relative, in.sun, sunlight(in.relative), cloud_shadow(in.relative));
    let distance = length(in.relative);
    return vec4<f32>(through_medium(c, in.relative / distance, distance), 1.0);
}
@fragment
fn fs(in: Varying) -> @location(0) vec4<f32> { return shown(in); }
@fragment
fn fs_fading(in: Varying) -> @location(0) vec4<f32> {
    if grain(in.clip.xy) < in.more.w { discard; }
    return shown(in);
}

struct Baked {
    @builtin(position) clip: vec4<f32>,
    @location(0) normal: vec3<f32>,
    @location(1) stroke: vec4<f32>,
    @location(2) deep: f32,
}
@vertex
fn vs_bake(in: Vertex) -> Baked {
    let kind = u32(in.look.z + 0.5);
    let k = foliage.kinds[kind];
    let n = facing_of(in.look.xy, in.look.w);
    let r = right_of(n);
    let u = cross(n, r);
    // The stroke is turned as it is to an eye that looks along `n`.
    let c = in.corner.xy * LEAF_M;
    // Nothing under the ground: a picture is not hidden by it everywhere.
    var at = in.at.xyz * SPAN_M;
    at.y = max(at.y, -0.3);
    let p = (at + r * c.x + u * c.y - vec3<f32>(0.0, k.x, 0.0)) / k.y;
    var out: Baked;
    out.clip = vec4<f32>(dot(p, r), dot(p, u), dot(p, n) * 0.5 + 0.5, 1.0);
    out.normal = in.normal.xyz;
    out.stroke = in.stroke;
    out.stroke.z += c.y * 0.22;
    out.deep = dot(p, n);
    return out;
}
struct Kept { @location(0) a: vec4<f32>, @location(1) b: vec4<f32> }
@fragment
fn fs_bake(in: Baked) -> Kept {
    return Kept(
        vec4<f32>(normalize(in.normal) * 0.5 + 0.5, 1.0),
        vec4<f32>(in.stroke.x + 0.5, in.stroke.y, in.stroke.z * 0.7 + 0.15, in.deep * 0.5 + 0.5));
}

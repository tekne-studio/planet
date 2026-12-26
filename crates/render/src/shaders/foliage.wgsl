// What every way of drawing a plant shares: where its record stands, the
// wind, the light, and the ways its pictures are taken from.

struct Foliage {
    // Where a picture begins and is whole, where its depth is a card's, and
    // from where the nearest picture alone is drawn, metres.
    rings: vec4<f32>,
    // x: how far trees are drawn. y: from where they go. z: the near plane.
    // w: the share of the bushes drawn.
    reach: vec4<f32>,
    // The middle of each kind, its radius, its top, and how far it reaches
    // from its axis, a share of the radius.
    kinds: array<vec4<f32>, KINDS>,
    leaves: array<vec4<f32>, KINDS>,
    barks: array<vec4<f32>, KINDS>,
    // x: 1 while the trees are drawn. y: how far bushes are drawn. z: from
    // where they go.
    shown: vec4<f32>,
}
@group(1) @binding(0) var<uniform> foliage: Foliage;

// How much of a plant is left this far off.
fn left_at(kind: u32, d: f32) -> f32 {
    let ends = select(foliage.shown.zy, foliage.reach.yx, kind < TREES);
    return 1.0 - smoothstep(ends.x, ends.y, d);
}

const TAU: f32 = 6.2831853;

struct Stand {
    root: vec3<f32>,
    x: vec3<f32>,
    up: vec3<f32>,
    z: vec3<f32>,
    // The wind's shear, along x and z a metre of height.
    lean: vec2<f32>,
}

fn stood(root: vec3<f32>, forward: vec3<f32>) -> Stand {
    let world = view.camera.xyz + root;
    let up = normalize(world);
    let x = normalize(forward - up * dot(forward, up));
    let z = cross(x, up);
    // One wind for the tree and its picture, by the world's clock: whole
    // turns of it a cycle, so it runs on where the clock wraps.
    let along = normalize(cross(up, vec3<f32>(0.37, 0.81, 0.45)));
    let a = dot(world, along);
    let t = view.flags.y * TAU;
    let gust = 0.010 + 0.014 * sin(a / 23.0 - t / 8.0) + 0.006 * sin(a / 7.0 - t / 3.0);
    return Stand(root, x, up, z, vec2<f32>(dot(along, x), dot(along, z)) * gust);
}

// A foot on sloping ground, in the tree's own metres: roots and flare follow
// the ground, `slope` its rise a metre along x and z, and the trunk over them
// stands as it is. A root keeps its length along the ground, so none is drawn
// out into a spike.
const TRUNK_M: vec2<f32> = vec2<f32>(0.3, 2.0);
fn footed(at: vec3<f32>, slope: vec2<f32>) -> vec3<f32> {
    let hold = 1.0 - smoothstep(TRUNK_M.x, TRUNK_M.y, at.y);
    let out = length(at.xz);
    if hold <= 0.0 || out < 1e-3 { return at; }
    let rise = dot(slope, at.xz) / out;
    let laid = mix(1.0, 1.0 / sqrt(1.0 + rise * rise), hold * smoothstep(0.5, 1.4, out));
    return vec3<f32>(at.x * laid, at.y + rise * out * laid * hold, at.z * laid);
}

fn grain(at: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(floor(at) + 0.5, vec2<f32>(0.06711056, 0.00583715))));
}

fn mixed(kind: u32, warm: f32, wood: f32, tint: f32) -> vec3<f32> {
    let lean = (warm * LEAN + tint * 0.5) * vec3<f32>(1.0, 0.22, -0.5);
    return mix(foliage.leaves[kind].rgb * (1.0 + lean), foliage.barks[kind].rgb * (1.45 + 0.35 * warm), wood);
}

// How far a leaf is looked up towards the sun in its shadow maps: past what
// its own crown's near leaves cast, never past the crown beside it.
const SKIN_M: f32 = 1.6;

// How far a leaf's own tone leans.
const LEAN: f32 = 0.6;

// Three masses, a bright top, a halftone and a dark belly, each lit by what
// reaches it: the shade by the sky, the other two by the sun as well.
fn painted(mid: vec3<f32>, n: vec3<f32>, up: vec3<f32>, value: f32, height: f32, dense: f32, relative: vec3<f32>, sun: f32, day: f32, cloud: f32) -> vec3<f32> {
    let high = dot(up, view.sun.xyz);
    let direct = day * sun * cloud * smoothstep(-0.03, 0.75, high) * 1.25;
    let v = value - dense * 0.30 * (1.0 - smoothstep(0.35, 0.95, height));
    let x = dot(n, view.sun.xyz) * 0.62 + (v - 0.5) * 1.05;
    let shade = vec3<f32>(0.27, 0.35, 0.40) * (0.45 + 1.5 * clamp(v, 0.0, 1.0));
    let tone = vec3<f32>(0.92, 0.96, 0.95);
    let light = vec3<f32>(2.75, 2.45, 2.05);
    let facing = 0.86 + 0.14 * dot(n, up);
    let sunned = mix(mix(shade, tone, smoothstep(-0.02, 0.24, x)), light, smoothstep(0.36, 0.66, x)) - shade;
    let open = clamp(v, 0.05, 1.0);
    // What the lit ground sends back up into a belly.
    let back = vec3<f32>(0.16, 0.17, 0.07) * day * max(high, 0.0) * (0.5 - 0.5 * dot(n, up)) * (1.0 - 0.7 * dense);
    let sky = shade * day * mix(0.62, 1.0, sun) + back + (STARLIGHT + moonlight(up)) * open;
    return mid * ((sky + sunned * direct) * facing * GAIN + lamplight(relative, n));
}
const GAIN: f32 = 0.92;

fn facing_of(node: vec2<f32>, grid: f32) -> vec3<f32> {
    let e = node / (grid - 1.0) * 2.0 - 1.0;
    let p = vec2<f32>(e.x + e.y, e.x - e.y) * 0.5;
    let n = normalize(vec3<f32>(p.x, max(1.0 - abs(p.x) - abs(p.y), 0.0), p.y));
    return select(n, normalize(vec3<f32>(1e-4, 1.0, 1e-4)), n.y > 0.99999);
}
fn right_of(n: vec3<f32>) -> vec3<f32> { return normalize(vec3<f32>(n.z, 0.0, -n.x)); }

fn node_of(way: vec3<f32>, grid: f32) -> vec2<f32> {
    let q = way.xz / (abs(way.x) + abs(way.y) + abs(way.z));
    return (vec2<f32>(q.x + q.y, q.x - q.y) * 0.5 + 0.5) * (grid - 1.0);
}

// The two pictures of a plant halved, or brought from the size they are taken
// at to the size they are kept at.
@group(0) @binding(0) var a: texture_2d<f32>;
@group(0) @binding(1) var b: texture_2d<f32>;
@group(0) @binding(2) var smooth_: sampler;
@vertex
fn vs(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    return vec4<f32>(vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u)) * 2.0 - 1.0, 0.0, 1.0);
}
struct Kept { @location(0) a: vec4<f32>, @location(1) b: vec4<f32> }
@fragment
fn fs_half(@builtin(position) at: vec4<f32>) -> Kept {
    let uv = at.xy * 2.0 / vec2<f32>(textureDimensions(a));
    return Kept(textureSampleLevel(a, smooth_, uv, 0.0), textureSampleLevel(b, smooth_, uv, 0.0));
}
@fragment
fn fs_quarter(@builtin(position) at: vec4<f32>) -> Kept {
    let size = vec2<f32>(textureDimensions(a));
    var out = Kept(vec4<f32>(0.0), vec4<f32>(0.0));
    for (var i = 0; i < 4; i++) {
        let uv = (at.xy * 4.0 + vec2<f32>(f32(i & 1), f32(i >> 1u)) * 2.0 - 1.0) / size;
        out.a += textureSampleLevel(a, smooth_, uv, 0.0) * 0.25;
        out.b += textureSampleLevel(b, smooth_, uv, 0.0) * 0.25;
    }
    return out;
}

// What was kept by its cover without it, and past the crown's rim what its
// coarser self holds there: the rim is the cover's alone, so no block of a
// packed picture holds an edge in the rest.
@group(1) @binding(0) var past_a: texture_2d<f32>;
@group(1) @binding(1) var past_b: texture_2d<f32>;
fn bled(at: vec2<f32>, coarsest: bool) -> Kept {
    let q = vec2<i32>(at);
    let own = Kept(textureLoad(a, q, 0), textureLoad(b, q, 0));
    let cover = own.a.a;
    let share = clamp(cover * 4.0, 0.0, 1.0);
    var past = Kept(vec4<f32>(0.5), vec4<f32>(0.5));
    if !coarsest {
        // A few pictures side by side: each reads its own alone.
        let cell = vec2<f32>(textureDimensions(a)) / CELLS;
        let own_cell = floor(at / cell);
        let uv = (own_cell + clamp(at / cell - own_cell, 1.0 / cell, 1.0 - 1.0 / cell)) / CELLS;
        past = Kept(textureSampleLevel(past_a, smooth_, uv, 0.0), textureSampleLevel(past_b, smooth_, uv, 0.0));
    }
    let over = 1.0 / max(cover, 0.004);
    return Kept(vec4<f32>(mix(past.a.rgb, min(own.a.rgb * over, vec3<f32>(1.0)), share), cover),
        mix(past.b, min(own.b * over, vec4<f32>(1.0)), share));
}
@fragment
fn fs_bleed(@builtin(position) at: vec4<f32>) -> Kept { return bled(at.xy, false); }
@fragment
fn fs_bleed_last(@builtin(position) at: vec4<f32>) -> Kept { return bled(at.xy, true); }

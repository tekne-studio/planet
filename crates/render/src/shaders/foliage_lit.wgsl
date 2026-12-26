// What reaches a plant in the view: the day and the clouds over its root, and
// the share of the sun the crowns and the hills leave at a point of it.
fn air_at(root: vec3<f32>) -> vec2<f32> { return vec2<f32>(sunlight(root), cloud_shadow(root)); }

fn crown_sun(relative: vec3<f32>) -> f32 {
    if view.flags.w < 0.5 { return 1.0; }
    let at = relative + view.sun.xyz * SKIN_M;
    let fade = view.shadow_maps.w;
    var lit = vec2<f32>(0.0);
    var left = 1.0;
    for (var cascade = 0u; cascade < SHADOW_CASCADES; cascade++) {
        let begun = quick(at, cascade);
        if begun.y <= 0.0 { continue; }
        var next = begun.x;
        if cascade < SHADOW_FADED && fade > 0.0 { next = quick(at, SHADOW_CASCADES + cascade).x; }
        lit += left * begun.y * vec2<f32>(begun.x, next);
        left *= 1.0 - begun.y;
        if left <= 0.0 { break; }
    }
    lit += left;
    return mix(lit.x, lit.y, fade);
}

// One look where the ground takes nine: strokes hide its grain.
fn quick(at: vec3<f32>, layer: u32) -> vec2<f32> {
    let p = (view.shadow_clip[layer] * vec4<f32>(at, 1.0)).xyz;
    let covers = 1.0 - smoothstep(0.78, 0.97, max(abs(p.x), abs(p.y)));
    if covers <= 0.0 || p.z <= 0.0 || p.z >= 1.0 { return vec2<f32>(1.0, 0.0); }
    let uv = p.xy * vec2<f32>(0.5, -0.5) + 0.5;
    return vec2<f32>(textureSampleCompareLevel(shadow_map, shadow_sampler, uv, i32(layer), p.z), covers);
}

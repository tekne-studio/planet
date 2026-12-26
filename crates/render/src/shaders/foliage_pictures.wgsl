// The pictures of every kind, side by side in a few layers: how a leaf faces
// and what it covers in one, how it is painted and how deep it stands in the
// other. Two levels are large; the rest are apart, never packed: a block of a
// small one would hold a crown's whole width.
@group(2) @binding(0) var large_a: texture_2d_array<f32>;
@group(2) @binding(1) var large_b: texture_2d_array<f32>;
@group(2) @binding(2) var small_a: texture_2d_array<f32>;
@group(2) @binding(3) var small_b: texture_2d_array<f32>;
@group(2) @binding(4) var smooth_: sampler;

// Ways a kind is pictured from, a side of their grid, and a picture's number.
fn grid_of(kind: u32) -> f32 { return select(BUSH_GRID, TREE_GRID, kind < TREES); }
fn picture_of(kind: u32, node: vec2<f32>) -> u32 {
    let first = f32(min(kind, TREES)) * TREE_GRID * TREE_GRID + f32(max(kind, TREES) - TREES) * BUSH_GRID * BUSH_GRID;
    return u32(first + node.y * grid_of(kind) + node.x + 0.5);
}

// A picture's cell in its layer, and the layer: four are taken at once, a
// square of them.
fn cell_of(picture: u32) -> vec3<f32> {
    let square = picture / 4u;
    let own = vec2<u32>(picture % 2u, picture / 2u % 2u);
    let across = ACROSS / 2u;
    let place = vec2<u32>(square % across, square / across % across) * 2u + own;
    return vec3<f32>(vec2<f32>(place), f32(square / (across * across)));
}
fn size_of() -> f32 { return f32(textureDimensions(large_a).x) / f32(ACROSS); }

// Where a point of a picture is in its layer, held off its neighbours by half
// a texel of the coarser level read.
fn within(cell: vec3<f32>, q: vec2<f32>, lod: f32) -> vec2<f32> {
    let half_ = 0.5 * exp2(ceil(lod)) / size_of();
    return (cell.xy + clamp(q, vec2<f32>(half_), vec2<f32>(1.0 - half_))) / f32(ACROSS);
}
fn look_a(cell: vec3<f32>, q: vec2<f32>, wanted: f32) -> vec4<f32> {
    let lod = min(wanted, log2(size_of()));
    let uv = within(cell, q, lod);
    let layer = i32(cell.z);
    let small = textureSampleLevel(small_a, smooth_, uv, layer, max(lod - 2.0, 0.0));
    let large = textureSampleLevel(large_a, smooth_, uv, layer, min(lod, 1.0));
    return mix(large, small, clamp(lod - 1.0, 0.0, 1.0));
}
fn look_b(cell: vec3<f32>, q: vec2<f32>, wanted: f32) -> vec4<f32> {
    let lod = min(wanted, log2(size_of()));
    let uv = within(cell, q, lod);
    let layer = i32(cell.z);
    let small = textureSampleLevel(small_b, smooth_, uv, layer, max(lod - 2.0, 0.0));
    let large = textureSampleLevel(large_b, smooth_, uv, layer, min(lod, 1.0));
    return mix(large, small, clamp(lod - 1.0, 0.0, 1.0));
}

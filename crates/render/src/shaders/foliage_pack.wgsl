// The pictures of a plant packed in blocks of four texels a side, its
// two largest levels at once. BC7: one line of sixteen steps through a block's four
// channels (BC7's sixth mode). ASTC: one line of eight steps, ends of 192.
@group(0) @binding(0) var picture_a: texture_2d<f32>;
@group(0) @binding(1) var picture_b: texture_2d<f32>;
@group(0) @binding(2) var<storage, read_write> blocks: array<vec4<u32>>;
@group(0) @binding(3) var<uniform> tables: array<vec4<u32>, 128>;

var<private> texel: array<vec4<f32>, 16>;
var<private> choice: array<u32, 16>;
var<private> packed: vec4<u32>;
var<private> cursor: u32;

fn put(value: u32, bits: u32) {
    let word = cursor / 32u;
    let shift = cursor % 32u;
    packed[word] |= value << shift;
    if shift + bits > 32u { packed[word + 1u] |= value >> (32u - shift); }
    cursor += bits;
}

// An end as BC7 keeps it: seven bits a channel, and one all four share.
struct End { seven: vec4<u32>, last: u32, read: vec4<f32> }
fn end_of(v: vec4<f32>) -> End {
    var best: End;
    var least = 1e9;
    for (var p = 0u; p < 2u; p++) {
        let seven = vec4<u32>(clamp(round((v - f32(p)) / 2.0), vec4<f32>(0.0), vec4<f32>(127.0)));
        let read = vec4<f32>(seven * 2u + p);
        let off = dot(read - v, read - v);
        if off < least { least = off; best = End(seven, p, read); }
    }
    return best;
}

// ASTC's 192: the number nearest a byte, and the byte it is read as.
fn byte_at(at: u32) -> u32 { return (tables[at / 16u][(at / 4u) % 4u] >> ((at % 4u) * 8u)) & 255u; }
fn number_of(v: f32) -> u32 { return byte_at(u32(clamp(round(v), 0.0, 255.0))); }
fn read_of(number: u32) -> f32 { return f32(byte_at(256u + number)); }
fn ends_read(v: vec4<f32>) -> vec4<f32> {
    if ASTC {
        return vec4<f32>(read_of(number_of(v.x)), read_of(number_of(v.y)), read_of(number_of(v.z)), read_of(number_of(v.w)));
    }
    return end_of(v).read;
}

const STEPS: f32 = select(15.0, 7.0, ASTC);

fn pack() {
    var mean = vec4<f32>(0.0);
    for (var i = 0; i < 16; i++) { mean += texel[i] / 16.0; }
    var axis = vec4<f32>(0.0);
    for (var i = 0; i < 16; i++) {
        let d = texel[i] - mean;
        if dot(d, d) > dot(axis, axis) { axis = d; }
    }
    for (var turn = 0; turn < 5; turn++) {
        var next = vec4<f32>(0.0);
        for (var i = 0; i < 16; i++) { let d = texel[i] - mean; next += d * dot(d, axis); }
        let long = length(next);
        if long < 1e-6 { break; }
        axis = next / long;
    }
    axis /= max(length(axis), 1e-6);
    var span = vec2<f32>(1e9, -1e9);
    for (var i = 0; i < 16; i++) {
        let along = dot(texel[i] - mean, axis);
        span = vec2<f32>(min(span.x, along), max(span.y, along));
    }
    var a = clamp(mean + axis * span.x, vec4<f32>(0.0), vec4<f32>(255.0));
    var b = clamp(mean + axis * span.y, vec4<f32>(0.0), vec4<f32>(255.0));
    var best = array<vec4<f32>, 2>(a, b);
    var least = 1e12;
    for (var turn = 0; turn < 3; turn++) {
        let low = ends_read(a);
        let high = ends_read(b);
        let way = high - low;
        let over = 1.0 / max(dot(way, way), 1e-6);
        var chosen: array<u32, 16>;
        var off = 0.0;
        var fit = vec3<f32>(0.0);
        var ax = vec4<f32>(0.0);
        var bx = vec4<f32>(0.0);
        for (var i = 0; i < 16; i++) {
            let t = round(clamp(dot(texel[i] - low, way) * over, 0.0, 1.0) * STEPS) / STEPS;
            chosen[i] = u32(t * STEPS + 0.5);
            let d = low + way * t - texel[i];
            off += dot(d, d);
            fit += vec3<f32>((1.0 - t) * (1.0 - t), t * (1.0 - t), t * t);
            ax += (1.0 - t) * texel[i];
            bx += t * texel[i];
        }
        if off < least { least = off; best = array<vec4<f32>, 2>(a, b); choice = chosen; }
        let det = fit.x * fit.z - fit.y * fit.y;
        if abs(det) < 1e-4 { break; }
        a = clamp((ax * fit.z - bx * fit.y) / det, vec4<f32>(0.0), vec4<f32>(255.0));
        b = clamp((bx * fit.x - ax * fit.y) / det, vec4<f32>(0.0), vec4<f32>(255.0));
    }
    packed = vec4<u32>(0u);
    cursor = 0u;
    if ASTC { write_astc(best[0], best[1]); } else { write_bc7(best[0], best[1]); }
}

fn write_bc7(low: vec4<f32>, high: vec4<f32>) {
    // The first choice is kept without its high bit: the ends turn round.
    let turned = choice[0] >= 8u;
    let a = end_of(select(low, high, turned));
    let b = end_of(select(high, low, turned));
    put(64u, 7u);
    for (var c = 0; c < 4; c++) { put(a.seven[c], 7u); put(b.seven[c], 7u); }
    put(a.last, 1u);
    put(b.last, 1u);
    for (var i = 0; i < 16; i++) {
        put(select(choice[i], 15u - choice[i], turned), select(4u, 3u, i == 0));
    }
}

fn write_astc(low: vec4<f32>, high: vec4<f32>) {
    var a = vec4<u32>(number_of(low.x), number_of(low.y), number_of(low.z), number_of(low.w));
    var b = vec4<u32>(number_of(high.x), number_of(high.y), number_of(high.z), number_of(high.w));
    // The brighter end is the second, or the block is read another way.
    let turned = read_of(b.x) + read_of(b.y) + read_of(b.z) < read_of(a.x) + read_of(a.y) + read_of(a.z);
    if turned { let c = a; a = b; b = c; }
    // Four by four weights of three bits; one part; its ends as they are.
    put(0x53u, 11u);
    put(0u, 2u);
    put(12u, 4u);
    let n = array<u32, 8>(a.x, b.x, a.y, b.y, a.z, b.z, a.w, b.w);
    let first = trits(n[0] >> 6u, n[1] >> 6u, n[2] >> 6u, n[3] >> 6u, n[4] >> 6u);
    put(n[0] & 63u, 6u); put(first & 3u, 2u);
    put(n[1] & 63u, 6u); put((first >> 2u) & 3u, 2u);
    put(n[2] & 63u, 6u); put((first >> 4u) & 1u, 1u);
    put(n[3] & 63u, 6u); put((first >> 5u) & 3u, 2u);
    put(n[4] & 63u, 6u); put(first >> 7u, 1u);
    let second = trits(n[5] >> 6u, n[6] >> 6u, n[7] >> 6u, 0u, 0u);
    put(n[5] & 63u, 6u); put(second & 3u, 2u);
    put(n[6] & 63u, 6u); put((second >> 2u) & 3u, 2u);
    put(n[7] & 63u, 6u); put((second >> 4u) & 1u, 1u);
    // The weights stand from the far end, each turned round.
    for (var i = 0u; i < 16u; i++) {
        let w = select(choice[i], 7u - choice[i], turned);
        cursor = 125u - i * 3u;
        put(reverseBits(w) >> 29u, 3u);
    }
}
fn trits(a: u32, b: u32, c: u32, d: u32, e: u32) -> u32 {
    return byte_at(512u + a + 3u * b + 9u * c + 27u * d + 81u * e);
}

// Blocks of a level's row, and where the second level's begin.
const ROWS: array<u32, 2> = array(SIDE / 4u * CELLS, SIDE / 8u * CELLS);
const SECOND: u32 = ROWS[0] * ROWS[0];
const WHOLE: u32 = SECOND + ROWS[1] * ROWS[1];

@compute @workgroup_size(64)
fn cs(@builtin(global_invocation_id) id: vec3<u32>) {
    if id.x >= WHOLE * 2u { return; }
    let at = id.x % WHOLE;
    let level = u32(at >= SECOND);
    let own = at - level * SECOND;
    let place = vec2<u32>(own % ROWS[level], own / ROWS[level]) * 4u;
    for (var i = 0u; i < 16u; i++) {
        let q = place + vec2<u32>(i % 4u, i / 4u);
        if id.x < WHOLE { texel[i] = textureLoad(picture_a, q, level) * 255.0; }
        else { texel[i] = textureLoad(picture_b, q, level) * 255.0; }
    }
    pack();
    blocks[id.x] = packed;
}

// A plant's file: each quad of its wood, each heart and each leaf once, by
// columns, the leaves by where they stand, so that a general packer finds
// what repeats. Little endian; `crates/gaia/src/flora/model.rs` reads it.
import { unit, type V } from './vector';
import type { Leaf, Plant } from './lay';

/** Metres a whole of 16 bits spans, either way. */
const SPAN = 16;
/** Steps a metre a leaf's middle is kept to. */
const LEAF = 256;

export function file(plant: Plant): Uint8Array {
	const { quads, hearts } = plant;
	const bytes: number[] = [];
	const whole = (x: number) => Math.round((x / SPAN) * 32767);
	const signed = (of: number[]) =>
		of.forEach((x) => bytes.push(Math.round(Math.max(-1, Math.min(1, x)) * 127) & 255));
	const small = (of: number[]) =>
		of.forEach((x) => bytes.push(Math.max(0, Math.min(255, Math.round(x)))));
	// Whole numbers, each as its step from the one before, low bytes then high.
	const steps = (of: number[]) => {
		let was = 0;
		const by = of.map((x) => {
			const d = x - was;
			was = x;
			return (d << 1) ^ (d >> 31);
		});
		if (by.some((x) => x > 65535)) throw new Error('a step too long');
		by.forEach((x) => bytes.push(x & 255));
		by.forEach((x) => bytes.push(x >> 8));
	};
	const normals = (of: V[]) => {
		const flat = of.map(octahedral);
		signed(flat.map(([x]) => x));
		signed(flat.map(([, z]) => z));
	};

	// The corners the quads share, by when each is first met: the trunk's
	// rings first, from under the ground up.
	const places: V[] = [];
	const known = new Map<string, number>();
	const corner = (at: V) => {
		const own = at.map(whole) as V;
		const key = own.join();
		const place = known.get(key) ?? places.push(own) - 1;
		known.set(key, place);
		return place;
	};
	const corners = quads.map((q) => q.at.map(corner));
	for (let k = 0; k < 3; k++) steps(places.map((p) => p[k]));
	for (let k = 0; k < 4; k++) steps(corners.map((c) => c[k]));
	normals(quads.map((q) => unit(q.n)));
	signed(quads.map((q) => q.tone));
	signed(quads.map((q) => q.value));

	for (let k = 0; k < 6; k++) steps(hearts.map((h) => whole([...h.c, ...h.r][k])));
	hearts.forEach((h) => signed(h.values));

	const leaves = plant.leaves.map((leaf) => ({ leaf, at: near(leaf) }));
	const sorted = leaves.sort((a, b) => a.at - b.at).map(({ leaf }) => leaf);
	for (let k = 0; k < 3; k++) steps(sorted.map((l) => Math.round(l.at[k] * LEAF)));
	normals(sorted.map((l) => l.n));
	signed(sorted.map((l) => l.warm));
	signed(sorted.map((l) => l.value));
	sorted.forEach((l) => bytes.push(Math.round((l.spin / (2 * Math.PI)) * 256) & 255));
	small(sorted.map((l) => l.half * 400));
	small(sorted.map((l) => l.long * 50));

	const head = new DataView(new ArrayBuffer(56));
	const sizes = [plant.top, plant.wide, plant.middle, plant.radius];
	[...sizes, ...plant.leaf, ...plant.bark, plant.star].forEach((x, i) => head.setFloat32(i * 4, x, true));
	const { sides, rings } = plant.trunk;
	[places.length, quads.length, hearts.length, sorted.length, sides, rings].forEach((n, i) =>
		head.setUint16(44 + i * 2, n, true)
	);
	return new Uint8Array([...new Uint8Array(head.buffer), ...bytes]);
}

/** A direction on the unfolded faces of an eight-sided die. */
function octahedral(n: V): [number, number] {
	const all = Math.abs(n[0]) + Math.abs(n[1]) + Math.abs(n[2]);
	const [x, z] = [n[0] / all, n[2] / all];
	if (n[1] >= 0) return [x, z];
	return [(1 - Math.abs(z)) * (x < 0 ? -1 : 1), (1 - Math.abs(x)) * (z < 0 ? -1 : 1)];
}

/** A leaf's place along a curve that fills space: near ones have near ones. */
function near(leaf: Leaf): number {
	const cell = leaf.at.map((x) => (Math.round(x * LEAF) + 4096) >> 4);
	let place = 0;
	for (let bit = 9; bit >= 0; bit--) for (const x of cell) place = place * 2 + ((x >> bit) & 1);
	return place;
}

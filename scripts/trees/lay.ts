// Lays a tree or a bush from a few boughs and a few masses drawn by hand: a
// ring of wood after another along each bough, a dark heart in each mass, and
// leaves scattered over the clumps that swell from it. The same drawing and
// seed lay the same plant, leaf by leaf.
import { add, along, cross, curve, dot, length, mix, mul, sub, unit, type V } from './vector';

/** A bough: the points it runs by, and its radius at each end. */
export type Limb = {
	at: V[];
	r: [number, number];
	sides?: number;
	steps?: number;
	/** A root: it starts within the trunk and its foot goes under the ground. */
	root?: boolean;
};

/** A mass of the crown: its middle and half sizes, how many clumps swell
 * from it and how many small tufts ring it, and how warm its leaves are:
 * by chance without a tone. */
export type Mass = { c: V; r: V; clumps: number; tufts: number; tone?: number };

/** What a plant of a slot may cost and measure: a picture of it far off is
 * sized for the slot, so a new drawing is fitted into it. */
export type Slot = { triangles: number; vertices: number; wide: number; top: number; radius: number };

export type Drawing = {
	slot: Slot;
	seed: number;
	/** The trunk first. */
	wood: Limb[];
	masses: Mass[];
	/** Linear colours. */
	leaf: V;
	bark: V;
	/** Half a leaf, metres, and how wide it is against its length. */
	size: number;
	star: number;
	long?: number;
	/** How far leaves hang by their tips, 0 to 1; without it they lie any way. */
	droop?: number;
	/** How far the crown is lit as one mass, 0 to 1, rather than as its parts. */
	one: number;
	/** How much of a mass its dark heart fills; 0 for none. */
	heart: number;
	/** How close two leaves may stand, a share of both their halves. */
	crowd: number;
	/** How far a leaf may stand off its clump, and how much it faces up. */
	lift?: number;
	up?: number;
};

export type Quad = { at: V[]; n: V; tone: number; value: number };
export type Heart = { c: V; r: V; values: number[] };
export type Leaf = { at: V; n: V; half: number; value: number; warm: number; spin: number; long: number };

export type Plant = {
	/** How high it stands, how far it reaches from its axis, and the ball
	 * about `middle` that holds it. */
	top: number;
	wide: number;
	middle: number;
	radius: number;
	leaf: V;
	bark: V;
	star: number;
	/** The trunk's sides and rings: its quads come first, ring by ring from
	 * the ground's underside up. */
	trunk: { sides: number; rings: number };
	quads: Quad[];
	hearts: Heart[];
	leaves: Leaf[];
};

/** A part of the crown leaves stand on: a mass itself, a clump or a tuft. */
type Lump = { c: V; r: V; mass: number; kind: 'mass' | 'clump' | 'tuft'; tone: number };

/** The golden angle: each next one of a scatter turned by it. */
const GOLDEN = 2.39996;
/** The most a leaf's corner stands from its middle: what its file can say. */
const CORNER = 0.349;
/** Leaves are tried this many times at most, each try let a little closer. */
const TRIES = 300000;
const PHI = (1 + Math.sqrt(5)) / 2;
/** The corners of the ball of twenty faces a heart is. */
const BALL: V[] = [
	[-1, PHI, 0], [1, PHI, 0], [-1, -PHI, 0], [1, -PHI, 0],
	[0, -1, PHI], [0, 1, PHI], [0, -1, -PHI], [0, 1, -PHI],
	[PHI, 0, -1], [PHI, 0, 1], [-PHI, 0, -1], [-PHI, 0, 1]
];
const BALL_FACES = 20;

/** A drawing laid, drawn in until it fits its slot. */
export function fitted(drawing: Drawing): Plant {
	const { wide, top, radius } = drawing.slot;
	let own = drawing;
	let plant = lay(own);
	for (let turn = 0; turn < 6; turn++) {
		if (plant.wide <= wide && plant.top <= top && plant.radius <= radius) break;
		const round = plant.radius > radius;
		const x = Math.min(1, (wide - 0.02) / plant.wide, round ? 0.985 : 1);
		const y = Math.min(1, (top - 0.02) / plant.top, round ? 0.99 : 1);
		const to = (v: V): V => [v[0] * x, v[1] * y, v[2] * x];
		own = {
			...own,
			wood: own.wood.map((limb) => (limb.root ? limb : { ...limb, at: limb.at.map(to) })),
			masses: own.masses.map((mass) => ({ ...mass, c: to(mass.c), r: to(mass.r) }))
		};
		plant = lay(own);
	}
	return plant;
}

function lay(d: Drawing): Plant {
	const roll = dice(d.seed);
	const lumps = lumped(d.masses, roll);
	const quads: Quad[] = [];
	const trunk = { sides: 0, rings: 0 };
	for (const limb of d.wood) {
		const rings = ringed(limb, d.wood[0]);
		if (limb === d.wood[0]) Object.assign(trunk, { sides: rings[0].at.length, rings: rings.length });
		quads.push(...skinned(limb, rings, lumps, roll));
	}
	const hearts = d.heart > 0 ? lumps.filter((l) => l.kind === 'mass').map((l) => hearted(l, d.heart, lumps)) : [];
	// How far each corner stands from the plant's axis, with what a leaf adds.
	const corners = [...quads.flatMap((q) => q.at), ...hearts.flatMap((h) => BALL.map((q) => on(h, unit(q))))].map(
		(at) => ({ at, more: 0 })
	);
	const triangles = quads.length * 2 + hearts.length * BALL_FACES;
	const vertices = quads.length * 4 + hearts.length * BALL.length;
	const room = Math.min(
		Math.floor(Math.floor(d.slot.triangles - triangles) / 3),
		Math.floor((d.slot.vertices - vertices) / 5)
	);
	const leaves = leaved(d, lumps, room, roll, (at, more) => corners.push({ at, more }));

	let [top, wide] = [0, 0];
	for (const { at, more } of corners) {
		top = Math.max(top, at[1] + more);
		wide = Math.max(wide, Math.hypot(at[0], at[2]) + more);
	}
	const middle = top / 2 - 0.1;
	let radius = 0;
	for (const { at, more } of corners) {
		// What is under the ground is no part of the ball.
		if (at[1] > -0.3) radius = Math.max(radius, Math.hypot(at[0], at[1] - middle, at[2]) + more);
	}
	return { top, wide, middle, radius, leaf: d.leaf, bark: d.bark, star: d.star, trunk, quads, hearts, leaves };
}

/** The parts of a crown: each mass, its clumps and its tufts. */
function lumped(masses: Mass[], roll: () => number): Lump[] {
	const lumps: Lump[] = [];
	masses.forEach((m, mass) => {
		const tone = m.tone ?? (roll() - 0.5) * 0.5;
		lumps.push({ c: m.c, r: mul(m.r, 0.72), mass, kind: 'mass', tone });
		// Even over a ball, none under `low`.
		const spot = (k: number, of: number, low: number): V => {
			const y = mix(low, 0.92, ((k + 0.5) / of + 0.2 * roll()) % 1);
			const turn = k * GOLDEN + mass * 1.7 + roll() * 0.7;
			const out = Math.sqrt(Math.max(0, 1 - y * y));
			return [Math.cos(turn) * out, y, Math.sin(turn) * out];
		};
		const off = (n: V, by: V): V => add(m.c, along(along(n, m.r), by));
		for (let k = 0; k < m.clumps; k++) {
			const n = spot(k, m.clumps, -0.35);
			const s = 0.34 + 0.2 * roll();
			const r: V = [m.r[0] * s, m.r[1] * s * 1.05, m.r[2] * s];
			lumps.push({ c: off(n, [0.62, 0.6, 0.62]), r, mass, kind: 'clump', tone: tone + (roll() - 0.5) * 0.5 });
		}
		for (let k = 0; k < m.tufts; k++) {
			const n = spot(k, m.tufts, -0.55);
			const s = 0.13 + 0.12 * roll();
			const size = Math.cbrt(m.r[0] * m.r[1] * m.r[2]) * s * 1.35;
			const r: V = [size * 1.15, size * 0.8, size * 1.15];
			lumps.push({ c: off(n, [0.98, 0.96, 0.98]), r, mass, kind: 'tuft', tone: tone + (roll() - 0.5) * 0.7 });
		}
	});
	return lumps;
}

/** The rings of a bough from its foot, and how far along it each stands, 0 to
 * 1. The trunk swells toward the ground and goes on under it; a root starts
 * at the trunk's middle and does too. */
function ringed(limb: Limb, trunk: Limb): { at: V[]; along: number }[] {
	const sides = limb.sides ?? 5;
	const steps = limb.steps ?? Math.max(3, (limb.at.length - 1) * (sides > 5 ? 2 : 1) + 1);
	const rings = Array.from({ length: steps }, (_, s) => {
		const t = s / (steps - 1);
		const at = curve(limb.at, t);
		const way = unit(sub(curve(limb.at, Math.min(1, t + 0.02)), curve(limb.at, Math.max(0, t - 0.02))));
		const u = unit(cross(way, Math.abs(way[0]) < 0.8 ? [1, 0, 0] : [0, 0, 1]));
		const w = cross(way, u);
		let r = mix(limb.r[0], limb.r[1], t ** 0.8);
		if (limb === trunk) r *= 1 + 0.45 * Math.max(0, 1 - at[1] / 0.9) ** 2;
		return Array.from({ length: sides }, (_, k): V => {
			const turn = (k / sides) * 2 * Math.PI;
			// None quite round.
			const out = r * (1 + 0.1 * Math.sin(k * 2.4 + limb.at[0][1] * 5));
			return add(at, add(mul(u, Math.cos(turn) * out), mul(w, Math.sin(turn) * out)));
		});
	});
	const placed = (first: number) => rings.map((at, k) => ({ at, along: (first + k) / (steps - 1) }));
	if (limb === trunk) {
		rings.unshift(rings[0].map((p): V => [p[0] * 0.94, -1.1, p[2] * 0.94]));
		return placed(-1);
	}
	if (!limb.root) return placed(0);
	let t = 0;
	while (t < 1 && curve(trunk.at, t)[1] < limb.at[0][1] + 0.25) t += 0.002;
	rings[0] = rings[0].map(() => curve(trunk.at, t));
	for (let s = 1; s < steps; s++) {
		const middle = curve(limb.at, s / (steps - 1))[1];
		rings[s] = rings[s].map((p): V => (p[1] < middle - 0.02 ? [p[0], -0.75, p[2]] : p));
	}
	const [before, tip] = limb.at.slice(-2);
	const end: V = [tip[0] + (tip[0] - before[0]) * 0.5, -0.8, tip[2] + (tip[2] - before[2]) * 0.5];
	rings.push(rings[steps - 1].map(() => end));
	return placed(0);
}

/** The quads between a bough's rings, each lit by the sky it sees. */
function skinned(
	limb: Limb,
	rings: { at: V[]; along: number }[],
	lumps: Lump[],
	roll: () => number
): Quad[] {
	const quads: Quad[] = [];
	for (let s = 0; s + 1 < rings.length; s++) {
		const [low, high] = [rings[s], rings[s + 1]];
		const axis = curve(limb.at, Math.max(0, Math.min(1, (low.along + high.along) / 2)));
		const sides = low.at.length;
		for (let k = 0; k < sides; k++) {
			const next = (k + 1) % sides;
			const at = [low.at[k], low.at[next], high.at[next], high.at[k]];
			let n = cross(sub(at[1], at[0]), sub(at[3], at[0]));
			if (length(n) < 1e-6) n = cross(sub(at[2], at[0]), sub(at[3], at[0]));
			const middle = mul(add(add(at[0], at[1]), add(at[2], at[3])), 0.25);
			if (dot(n, sub(middle, axis)) < 0) n = mul(n, -1);
			const value = 0.2 + 0.5 * sky(middle, lumps) + 0.1 * (roll() - 0.5);
			quads.push({ at, n, tone: roll() - 0.5, value });
		}
	}
	return quads;
}

/** The dark ball in a mass: what hides the far side of a crown. */
function hearted(mass: Lump, fill: number, lumps: Lump[]): Heart {
	const heart: Heart = { c: mass.c, r: mul(mass.r, fill), values: [] };
	heart.values = BALL.map((q) => 0.02 + 0.45 * sky(on(heart, unit(q)), lumps));
	return heart;
}

/** Leaves over the crown until there is room for no more, `reached` told of
 * each corner of each: its leaf's middle, and how far off it stands. */
function leaved(
	d: Drawing,
	lumps: Lump[],
	room: number,
	roll: () => number,
	reached: (at: V, more: number) => void
): Leaf[] {
	const whole = crowned(d.masses);
	const weights = lumps.map((l) => (l.r[0] * l.r[2] + l.r[1] * (l.r[0] + l.r[2])) * (l.kind === 'tuft' ? 1.7 : 1));
	const all = weights.reduce((a, b) => a + b, 0);
	const leaves: Leaf[] = [];
	for (let tries = 0; leaves.length < room && tries < TRIES; tries++) {
		let pick = roll() * all;
		let i = 0;
		while (i < weights.length - 1 && (pick -= weights[i]) > 0) i++;
		const lump = lumps[i];
		const y = roll() * 2 - 1;
		const turn = roll() * 2 * Math.PI;
		const out = Math.sqrt(1 - y * y);
		const n: V = [Math.cos(turn) * out, y, Math.sin(turn) * out];
		const off = 0.93 + (d.lift ?? 0.2) * roll() ** 2;
		const at = add(lump.c, mul(along(n, lump.r), off));
		if (at[1] < 0.05) continue;
		if (lumps.some((l) => l !== lump && l.kind !== 'tuft' && inside(at, l, 0.88))) continue;
		// One roll goes unused: the plants were drawn on this order of them.
		roll();
		const scale = lump.kind === 'tuft' ? 0.6 + 0.35 * roll() : n[1] < -0.2 ? 0.98 : 0.78 + 0.5 * roll();
		const half = Math.min(0.31, d.size * scale);
		const crowd = d.crowd * (1 - Math.min(0.5, tries / TRIES));
		if (leaves.some((l) => length(sub(l.at, at)) < (l.half + half) * crowd)) continue;

		const mass = d.masses[lump.mass];
		const ofMass = unit(within(at, mass.c, mass.r));
		const ofWhole = unit(within(at, whole.c, whole.r));
		const own = add(mul(n, 0.3), mul(ofMass, 0.7 * (1 - d.one) + 0.25));
		const facing = unit(add(own, add(mul(ofWhole, d.one), [0, d.up ?? 0.05, 0])));
		const high = (at[1] - whole.c[1]) / whole.r[1];
		const slow = drift(at, d.seed);
		// The inside is dark, the rim open, neighbours alike and few apart.
		const under = n[1] < -0.35 ? -0.06 : 0;
		const value = 0.1 + 0.66 * sky(at, lumps) + 0.08 * slow + 0.05 * high + 0.13 * (roll() - 0.5) + under;
		const warm = 0.45 * lump.tone + 0.22 * slow + 0.2 * high + 0.32 * (roll() - 0.5);
		const hangs = d.droop !== undefined;
		const spin = (hangs ? 1 : -1) * (Math.PI / 2) + (roll() - 0.5) * Math.PI * (hangs ? 1 - (d.droop ?? 0) : 1.25);
		const long = (d.long ?? 1.1) * (0.92 + 0.16 * roll());
		leaves.push({ at, n: facing, half, value, warm: Math.max(-0.5, Math.min(0.5, warm)), spin, long });
		// A tip, two shoulders and two corners of its foot, none quite in place.
		for (const [px, py] of [
			[1.28, 0], [0.3, d.star], [-0.72, d.star * 0.62], [-0.72, -d.star * 0.62], [0.3, -d.star]
		]) {
			const x = px * half * long * (0.95 + 0.1 * roll());
			const y = py * half * (0.95 + 0.1 * roll());
			const [sin, cos] = [Math.sin(spin), Math.cos(spin)];
			const held = [x * cos - y * sin, x * sin + y * cos].map((c) => Math.max(-CORNER, Math.min(CORNER, c)));
			reached(at, Math.hypot(held[0], held[1]));
		}
	}
	return leaves;
}

/** The crown as one mass, for its light. */
function crowned(masses: Mass[]): { c: V; r: V } {
	const ends = (sign: number) =>
		[0, 1, 2].map((k) => sign * Math.max(...masses.map((m) => sign * m.c[k] + m.r[k]))) as V;
	const [low, high] = [ends(-1), ends(1)];
	return {
		c: [(low[0] + high[0]) / 2, mix(low[1], high[1], 0.35), (low[2] + high[2]) / 2],
		r: [(high[0] - low[0]) / 2, (high[1] - low[1]) * 0.65, (high[2] - low[2]) / 2]
	};
}

/** Rays to the sky from a point, even over the half ball above it. */
const RAYS = Array.from({ length: 40 }, (_, i): V => {
	const y = (i + 0.5) / 40;
	const out = Math.sqrt(1 - y * y);
	return [Math.cos(i * GOLDEN) * out, y, Math.sin(i * GOLDEN) * out];
});

/** How much of the sky a point sees past the crown, 0 to 1, most of it
 * overhead. */
function sky(at: V, lumps: Lump[]): number {
	let [seen, all] = [0, 0];
	for (const ray of RAYS) {
		const weight = 0.35 + ray[1];
		all += weight;
		const shut = lumps.some((l) => {
			const o = within(at, l.c, l.r);
			const v: V = [ray[0] / l.r[0], ray[1] / l.r[1], ray[2] / l.r[2]];
			const b = dot(o, v);
			const meets = b * b - dot(v, v) * (dot(o, o) - 0.8);
			return meets > 0 && (-b + Math.sqrt(meets)) / dot(v, v) > 0.05;
		});
		if (!shut) seen += weight;
	}
	return seen / all;
}

/** A point as a ball sees it: 1 long on its skin. */
const within = (at: V, c: V, r: V): V => [(at[0] - c[0]) / r[0], (at[1] - c[1]) / r[1], (at[2] - c[2]) / r[2]];
const inside = (at: V, l: Lump, share: number) => length(within(at, l.c, l.r)) < share;
const on = (h: Heart, n: V): V => add(h.c, along(n, h.r));

/** A slow noise over the crown, -1 to 1. */
const drift = (p: V, s: number) =>
	(Math.sin(p[0] * 1.3 + s) +
		Math.sin(p[1] * 1.7 + s * 2.1 + p[0] * 0.6) +
		Math.sin(p[2] * 1.5 + s * 3.7 - p[1] * 0.5)) /
	3;

/** Rolls from 0 to 1, the same ones for the same seed. */
function dice(seed: number): () => number {
	let a = seed >>> 0;
	return () => {
		a = (a + 0x6d2b79f5) >>> 0;
		let t = Math.imul(a ^ (a >>> 15), 1 | a);
		t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
		return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
	};
}

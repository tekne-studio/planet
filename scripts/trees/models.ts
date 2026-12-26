// The trees and bushes that grow, each a few boughs and masses drawn by
// hand, metres, y up, its foot at the origin.
import type { Drawing, Limb, Mass, Slot } from './lay';
import type { V } from './vector';

const TREES = {
	broad: { triangles: 5580, vertices: 7772, wide: 5.3, top: 8.49, radius: 5.33 },
	slim: { triangles: 4722, vertices: 6524, wide: 2.23, top: 12.48, radius: 6.385 },
	bent: { triangles: 4500, vertices: 6292, wide: 5.78, top: 6.41, radius: 5.93 }
} satisfies Record<string, Slot>;
const BUSH: Slot = { triangles: 1500, vertices: 2500, wide: 2.4, top: 2.4, radius: 2.4 };

/** A colour as painted, in linear light. */
const srgb = (...c: V): V => c.map((n) => (n / 255) ** 2.2) as V;

const mass = (c: V, r: V, clumps: number, tufts: number, tone?: number): Mass => ({ c, r, clumps, tufts, tone });

/** A bough from a point of the wood to under a mass, bowed up on its way. */
const bough = (from: V, to: V, r: number, bow = 0.25, thin = 0.3): Limb => {
	const [x, y, z] = from.map((a, k) => a + (to[k] - a) * (k === 1 ? 0.45 - bow : 0.45));
	return { at: [from, [x, y, z], to], r: [r, r * thin], sides: 5, steps: 4 };
};

/** Roots about a trunk `r` thick, by where they turn, `out` long. */
const roots = (turns: number[], r: number, out: number): Limb[] =>
	turns.map((degrees, k) => {
		const turn = (degrees * Math.PI) / 180;
		const long = out * (0.8 + 0.4 * ((k * 0.618) % 1));
		const at = (away: number, y: number): V => [Math.cos(turn) * away, y, Math.sin(turn) * away];
		return {
			at: [at(r * 0.25, r * 2.3), at(r * 0.95, r * 0.9), at(long * 0.6, 0.12), at(long, -0.12)],
			r: [r * 0.62, r * 0.1],
			root: true
		};
	});

/** The common broad tree: its shelves of leaves apart, boughs to each. */
const broad: Drawing = {
	slot: TREES.broad,
	seed: 7,
	leaf: srgb(88, 132, 60),
	bark: srgb(98, 78, 62),
	size: 0.205,
	star: 0.8,
	one: 0.6,
	heart: 0.78,
	crowd: 0.56,
	wood: [
		{
			at: [[0, -0.2, 0], [0.14, 1.1, 0], [0.02, 2.2, 0.05], [-0.4, 3.3, 0], [-0.75, 4.7, -0.1], [-1.0, 6.1, -0.1]],
			r: [0.5, 0.12],
			sides: 8
		},
		{ at: [[0.02, 2.0, 0.05], [0.8, 2.8, 0.1], [1.8, 3.4, 0], [3.1, 4.0, -0.2]], r: [0.3, 0.08] },
		{ at: [[-0.2, 2.8, 0], [-1.1, 3.3, 0.2], [-2.1, 3.6, 0.3], [-3.2, 4.2, 0.4]], r: [0.24, 0.07] },
		bough([1.2, 3.05, 0.05], [1.9, 5.8, 0.2], 0.18, 0.05),
		bough([-0.35, 3.2, 0], [0.4, 4.7, 1.9], 0.17),
		bough([-0.35, 3.1, 0], [-0.2, 4.6, -2.0], 0.17),
		bough([-0.8, 4.9, -0.1], [-2.0, 6.2, 0.3], 0.11),
		bough([1.7, 4.9, 0.15], [2.9, 5.7, 0.5], 0.09),
		bough([-2.0, 3.6, 0.3], [-2.4, 4.9, -0.9], 0.1),
		...roots([10, 75, 140, 200, 262, 318], 0.5, 1.7)
	],
	masses: [
		mass([-3.35, 4.55, 0.5], [1.55, 0.85, 1.4], 5, 7),
		mass([3.3, 4.4, -0.35], [1.5, 0.85, 1.4], 5, 7),
		mass([0.45, 5.0, 2.1], [1.6, 0.9, 1.3], 5, 7),
		mass([-0.2, 4.95, -2.2], [1.6, 0.9, 1.25], 5, 6),
		mass([-1.25, 6.95, -0.1], [1.75, 1.15, 1.55], 6, 8, 0.25),
		mass([2.05, 6.35, 0.3], [1.45, 0.95, 1.35], 5, 7, 0.1),
		mass([-2.5, 5.45, -1.0], [0.95, 0.6, 0.9], 3, 4)
	]
};

/** Where the slim tree's storeys stand, the lowest first. */
const STOREYS: [V, V][] = [
	[[0.9, 4.6, 0.4], [1.25, 0.5, 1.15]],
	[[-1.0, 5.6, -0.5], [1.2, 0.5, 1.1]],
	[[0.7, 6.8, -0.7], [1.25, 0.52, 1.1]],
	[[-0.6, 7.9, 0.6], [1.2, 0.52, 1.1]],
	[[0.6, 9.1, 0.1], [1.05, 0.5, 1.0]],
	[[-0.3, 10.2, -0.1], [0.95, 0.55, 0.9]],
	[[0.1, 11.4, 0], [0.7, 0.75, 0.7]]
];

/** The slim tree: storeys on a bare stem, sky between them. */
const slim: Drawing = {
	slot: TREES.slim,
	seed: 29,
	leaf: srgb(66, 112, 66),
	bark: srgb(120, 104, 88),
	size: 0.195,
	star: 0.8,
	one: 0.35,
	heart: 0.7,
	crowd: 0.55,
	up: 0.2,
	wood: [
		{
			at: [[0, -0.2, 0], [-0.1, 2, 0], [0.12, 5, 0.05], [-0.08, 8, 0], [0.05, 11.4, 0]],
			r: [0.33, 0.06],
			sides: 7
		},
		...STOREYS.slice(0, 6).map(([[x, y, z]]) => bough([0, y - 1.0, 0], [x * 1.1, y - 0.15, z * 1.1], 0.11, 0.1)),
		...STOREYS.slice(0, 4).map(([[x, y, z]]) => bough([0, y - 0.7, 0], [-x * 0.5, y + 0.2, -z * 1.2], 0.06, 0.1)),
		...roots([20, 105, 170, 250, 320], 0.32, 1.0)
	],
	masses: STOREYS.map(([c, r], k) => mass(c, r, 5, 8, -0.15 + k * 0.07))
};

/** The bent tree: pads of leaves held far apart, as a garden pine's. */
const bent: Drawing = {
	slot: TREES.bent,
	seed: 41,
	leaf: srgb(100, 126, 60),
	bark: srgb(92, 72, 60),
	size: 0.195,
	star: 0.8,
	one: 0.35,
	heart: 0.76,
	crowd: 0.55,
	up: 0.15,
	wood: [
		{
			at: [[0, -0.2, 0], [-0.45, 0.9, 0.1], [-0.3, 2.0, 0.1], [0.7, 2.8, 0], [1.4, 3.7, -0.1], [1.2, 5.2, 0]],
			r: [0.46, 0.09],
			sides: 8
		},
		bough([0.8, 2.85, 0], [3.9, 3.35, 0.2], 0.2, 0.0),
		bough([-0.35, 1.9, 0.1], [-1.4, 3.2, 0.5], 0.18, 0.2),
		bough([1.3, 3.5, -0.1], [2.5, 4.3, -1.5], 0.13, 0.1),
		bough([1.1, 3.2, 0], [1.0, 3.8, 1.7], 0.13, 0.1),
		...roots([0, 60, 130, 185, 235, 300], 0.44, 1.6)
	],
	masses: [
		mass([4.2, 3.65, 0.2], [1.35, 0.52, 1.1], 5, 8, 0),
		mass([-1.5, 3.45, 0.55], [1.15, 0.5, 1.0], 4, 7, -0.05),
		mass([2.7, 4.55, -1.6], [1.25, 0.5, 1.0], 4, 7, 0.05),
		mass([1.0, 4.05, 1.9], [1.2, 0.5, 1.0], 4, 7, 0),
		mass([1.15, 5.6, 0], [1.4, 0.65, 1.2], 5, 8, 0.25)
	]
};

// The bushes: many thin stems from one foot, leaves down to the soil, wider
// than tall.

/** Points about the axis, none quite in its place. */
const round = (n: number, r: number, y: number, from = 0): V[] =>
	Array.from({ length: n }, (_, k) => {
		const turn = from + (k / n) * 2 * Math.PI;
		const loose = (by: number) => (k * by) % 1;
		return [
			Math.cos(turn) * r * (0.9 + 0.2 * loose(0.618)),
			y * (0.9 + 0.25 * loose(0.382)),
			Math.sin(turn) * r * (0.9 + 0.2 * loose(0.755))
		];
	});
const stem = ([x, y, z]: V, r = 0.035, bow = 0.2): Limb => ({
	at: [[x * 0.08, -0.15, z * 0.08], [x * (0.5 - bow), y * 0.55, z * (0.5 - bow)], [x, y, z]],
	r: [r, r * 0.4],
	sides: 3,
	steps: 3
});
const bush = { slot: BUSH, bark: srgb(104, 82, 62), crowd: 0.54, star: 0.8 };

const SKIRT = round(6, 0.82, 0.42);
const DOME = round(4, 0.5, 0.98, 0.5);
/** The round bush, full. */
const bushRound: Drawing = {
	...bush,
	seed: 61,
	leaf: srgb(84, 128, 58),
	size: 0.112,
	one: 0.8,
	heart: 0.66,
	lift: 0.3,
	wood: [...SKIRT, ...DOME].map((p) => stem(p)),
	masses: [
		mass([0, 0.72, 0], [0.95, 0.7, 0.95], 6, 6, 0),
		...SKIRT.map((p, k) => mass(p, [0.52, 0.44, 0.52], 2, 4, (k % 3) * 0.12 - 0.15)),
		...DOME.map((p, k) => mass(p, [0.5, 0.42, 0.5], 2, 5, 0.1 + (k % 2) * 0.15))
	]
};

const PADS = round(7, 1.28, 0.27, 0.3);
const INNER = round(4, 0.62, 0.5, 1.0);
/** The low bush, spreading in pads over the ground. */
const bushLow: Drawing = {
	...bush,
	seed: 67,
	leaf: srgb(100, 130, 62),
	size: 0.112,
	one: 0.45,
	heart: 0.62,
	lift: 0.3,
	up: 0.15,
	wood: [...PADS, ...INNER].map((p) => stem(p, 0.03, 0.05)),
	masses: [
		...PADS.map((p, k) => mass(p, [0.6, 0.3, 0.55], 2, 5, (k % 3) * 0.15 - 0.15)),
		...INNER.map((p, k) => mass(p, [0.6, 0.34, 0.6], 3, 5, 0.1 * k))
	]
};

/** Where each arching stem is highest: every other one nearer and higher. */
const ARCS = round(10, 1.0, 1.0, 0.2).map(([x, , z], k): V => {
	const [away, more] = k % 2 ? [1, 0] : [0.78, 0.35];
	return [x * away, 1.1 + 0.35 * ((k * 0.618) % 1) + more, z * away];
});
/** A share of the way along an arching stem: up, over and down again. */
const arch = ([x, y, z]: V, t: number): V => {
	const rise = t < 0.62 ? Math.sin(((t / 0.62) * Math.PI) / 2) : Math.cos(((t - 0.62) / 0.38) * 1.28);
	return [x * 1.35 * t, y * rise, z * 1.35 * t];
};
/** The arching bush, open: stems that hang their leaves to the ground. */
const bushArching: Drawing = {
	...bush,
	seed: 71,
	leaf: srgb(92, 134, 66),
	size: 0.11,
	star: 0.62,
	long: 1.3,
	droop: 0.55,
	one: 0.35,
	heart: 0,
	crowd: 0.5,
	lift: 0.4,
	wood: ARCS.map((p) => ({
		at: [[p[0] * 0.05, -0.15, p[2] * 0.05], ...[0.25, 0.5, 0.75, 1].map((t) => arch(p, t))],
		r: [0.034, 0.01],
		sides: 3,
		steps: 5
	})),
	masses: [
		...ARCS.flatMap((p, k) =>
			[0.42, 0.62, 0.82, 0.99].map((t, i) => {
				const r = 0.28 - 0.02 * i;
				return mass(arch(p, t), [r, 0.2, r], 1, 2, 0.2 - 0.1 * i + (k % 3) * 0.08);
			})
		),
		...round(3, 0.35, 0.25).map((p) => mass(p, [0.28, 0.24, 0.28], 1, 2, -0.2))
	]
};

/** Every model, by the name its file has. */
export const MODELS: Record<string, Drawing> = {
	broad,
	slim,
	bent,
	'bush-round': bushRound,
	'bush-low': bushLow,
	'bush-arching': bushArching
};

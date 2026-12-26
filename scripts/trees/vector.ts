// The little a plant's drawing asks of vectors.
export type V = [number, number, number];

export const add = (a: V, b: V): V => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
export const sub = (a: V, b: V): V => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
export const mul = (a: V, k: number): V => [a[0] * k, a[1] * k, a[2] * k];
/** Axis by axis. */
export const along = (a: V, b: V): V => [a[0] * b[0], a[1] * b[1], a[2] * b[2]];
export const dot = (a: V, b: V) => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
export const cross = (a: V, b: V): V => [
	a[1] * b[2] - a[2] * b[1],
	a[2] * b[0] - a[0] * b[2],
	a[0] * b[1] - a[1] * b[0]
];
export const length = (a: V) => Math.hypot(...a);
export const unit = (a: V): V => mul(a, 1 / Math.max(length(a), 1e-9));
export const mix = (a: number, b: number, t: number) => a + (b - a) * t;

/** The point a share of the way along the smooth curve through some points. */
export function curve(at: V[], t: number): V {
	const last = at.length - 1;
	const x = Math.min(t * last, last - 1e-6);
	const i = Math.floor(x);
	const f = x - i;
	const point = (k: number) => at[Math.max(0, Math.min(last, k))];
	const [a, b, c, d] = [point(i - 1), point(i), point(i + 1), point(i + 2)];
	return [0, 1, 2].map(
		(k) =>
			0.5 *
			(2 * b[k] +
				(c[k] - a[k]) * f +
				(2 * a[k] - 5 * b[k] + 4 * c[k] - d[k]) * f * f +
				(3 * b[k] - a[k] - 3 * c[k] + d[k]) * f ** 3)
	) as V;
}

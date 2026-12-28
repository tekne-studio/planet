import { expect, test } from 'bun:test';
import { altered, judged } from './pipelines';

const numbers = (source: string) => [...source.matchAll(/\d+\.\d+/g)].map(([text]) => Math.fround(Number(text)));

test('a shader moved is another program each turn, of the same shape', () => {
	const source = 'let a = 0.015 * x + 2.125; let b = vec4(p, 1.0); let c = v0.xy; let d = 1.5e-3;';
	const [first, second] = [altered(source, 3), altered(source, 6)];
	expect(first.replace(/\d+\.\d+/g, '#')).toBe(source.replace(/\d+\.\d+/g, '#'));
	for (const [i, value] of numbers(source).entries()) {
		const moved = value === 0.015 || Math.abs(value - 0.015) < 1e-6 || value === 2.125;
		expect(numbers(first)[i] !== value).toBe(moved);
		expect(numbers(second)[i] !== numbers(first)[i]).toBe(moved);
	}
});

test('a shader of whole numbers alone is moved by them, and never by its zeros', () => {
	expect(altered('vec4(0.0, 1.0, x, y)', 3)).toBe('vec4(0.0, 1.000003000000, x, y)');
});

const rows = (...each: number[]) => each.map((ms, i) => ({ label: `p${i}`, ms, chars: 1000 }));

test('a run holds under its ceilings, and fails over the one of each or of all', () => {
	expect(judged(rows(300, 2, 90)).held).toBe(true);
	expect(judged(rows(501, 2, 90)).held).toBe(false);
	expect(judged(rows(...Array(14).fill(480))).held).toBe(false);
	const broken = judged([{ label: 'broken', ms: 1, chars: 1000, error: 'no such entry' }]);
	expect(broken.held).toBe(false);
	expect(broken.lines[0]).toContain('no such entry');
});

test('a run the driver had in its cache fails, and says that it measured nothing', () => {
	const { held, lines } = judged(rows(6, 3, 1));
	expect(held).toBe(false);
	expect(lines).toHaveLength(1);
	expect(lines[0]).toContain('nothing was measured');
});

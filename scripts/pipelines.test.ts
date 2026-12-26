import { expect, test } from 'bun:test';
import { altered } from './pipelines';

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

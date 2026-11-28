import { describe, expect, test } from 'bun:test';
import { buttons, keys, shared } from '../../../../../arcade/emulator/emulator.json';
import { keyOf, keysNamed, type Button } from './keys';

describe("the console's keys", () => {
	test('each button has a key the page presses, and it presses that button', () => {
		for (const [button, bit] of Object.entries(buttons) as [Button, number][]) {
			expect(keys[keyOf(button) as keyof typeof keys]).toBe(bit);
		}
	});

	test("each button's first key is the first hand's, the one a hint names", () => {
		for (const [button, bit] of Object.entries(buttons) as [Button, number][]) {
			expect(shared[keyOf(button) as keyof typeof shared]).toBe(bit);
			const [named, ...more] = keysNamed([button]);
			expect(more).toEqual([]);
			expect(named.length).toBeGreaterThan(0);
			expect(named).not.toMatch(/^(Key|Digit|Numpad)|\//);
		}
	});

	test('a stick names its four ways by the first key of each, then the second', () => {
		const ways = keysNamed(['up', 'left', 'down', 'right']);
		expect(ways).toHaveLength(2);
		expect(ways.every((row) => [...row].length === 4)).toBe(true);
		expect(ways[0]).not.toBe(ways[1]);
	});
});

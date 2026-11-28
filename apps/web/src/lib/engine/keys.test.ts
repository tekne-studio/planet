import { describe, expect, test } from 'bun:test';
import { buttons, keys } from '../../../../../arcade/emulator/emulator.json';
import { keyOf, keysSaid, type Button } from './keys';

describe("the console's keys", () => {
	test('each button has a key the page presses, and it presses that button', () => {
		for (const [button, bit] of Object.entries(buttons) as [Button, number][]) {
			expect(keys[keyOf(button) as keyof typeof keys]).toBe(bit);
		}
	});

	test('a control names every key that presses it, each once, as a person reads it', () => {
		for (const button of Object.keys(buttons) as Button[]) {
			const named = keysSaid([button]).split(' / ');
			expect(named.length).toBeGreaterThan(0);
			expect(new Set(named).size).toBe(named.length);
			expect(named.every((name) => name.length > 0 && !/^(Key|Digit|Numpad)/.test(name))).toBe(true);
		}
		const ways = keysSaid(['up', 'left', 'down', 'right']).split(' / ');
		expect(ways.every((row) => [...row].length === 4)).toBe(true);
	});
});

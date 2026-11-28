import { describe, expect, test } from 'bun:test';
import { padded, pressedBy } from './reads';

describe('what a holder of the controls is pressed by', () => {
	test('every control the engine names, as the row says them', () => {
		const all = ['left', 'right', 'up', 'down', 'jump', 'sprint', 'start'];
		expect(pressedBy(all)).toEqual(['stick', 'jump', 'sprint', 'start']);
	});

	test('left and right alone are across, and a way up or down the stick', () => {
		expect(pressedBy(['left', 'right'])).toEqual(['across']);
		expect(pressedBy(['right'])).toEqual(['across']);
		expect(pressedBy(['up', 'start'])).toEqual(['stick', 'start']);
	});

	test('nothing read, nothing said', () => {
		expect(pressedBy([])).toEqual([]);
		expect(pressedBy(['jump'])).toEqual(['jump']);
	});

	test('a pad steers across by the cross or the stick, as the four ways', () => {
		expect(padded(['across', 'start'])).toEqual(['stick', 'start']);
		expect(padded(['stick', 'jump'])).toEqual(['stick', 'jump']);
	});
});

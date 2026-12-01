import { describe, expect, it } from 'bun:test';
import { Touches } from './touches';

const finger = (type: string, pointerId: number, target: EventTarget | null = null, isPrimary = false) => ({
	type,
	pointerId,
	pointerType: 'touch',
	isPrimary,
	target
});

describe('Touches', () => {
	it('tells a finger that lifted from one the page never heard lift', () => {
		const touches = new Touches();
		touches.hear(finger('pointerdown', 5, null, true));
		touches.hear(finger('pointermove', 5));
		touches.hear(finger('pointermove', 5));
		touches.hear(finger('pointerup', 5));
		touches.hear(finger('pointerdown', 6));
		touches.hear(finger('pointerdown', 7));
		touches.hear(finger('pointercancel', 7));
		expect(touches.lines()).toEqual(['5* none 2m up none', '6 none 0m …', '7 none 0m cancelled']);
	});

	it('keeps the last few, and hears no mouse', () => {
		const touches = new Touches(2);
		for (const id of [1, 2, 3]) touches.hear(finger('pointerdown', id));
		touches.hear({ ...finger('pointerdown', 9), pointerType: 'mouse' });
		expect(touches.lines()).toEqual(['2 none 0m …', '3 none 0m …']);
	});
});

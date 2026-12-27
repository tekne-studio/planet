import { expect, test } from 'bun:test';
import { keepScale } from './scale';

/** Whether the page keeps the event from the phone. */
function kept(page: EventTarget, kind: string, fingers?: number): boolean {
	const event = new Event(kind, { cancelable: true });
	if (fingers !== undefined) Object.assign(event, { touches: { length: fingers } });
	page.dispatchEvent(event);
	return event.defaultPrevented;
}

test('two fingers never scale the page, and one scrolls it', () => {
	const page = new EventTarget();
	const leave = keepScale(page);
	for (const kind of ['touchstart', 'touchmove']) {
		expect(kept(page, kind, 1)).toBe(false);
		expect(kept(page, kind, 2)).toBe(true);
	}
	expect(kept(page, 'gesturestart')).toBe(true);
	leave();
	expect(kept(page, 'touchstart', 2)).toBe(false);
});

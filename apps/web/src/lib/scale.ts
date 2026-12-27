/**
 * Keeps the page at its own scale under a phone's fingers: the world takes
 * every touch, so a page scaled over a panel would have no way back.
 *
 * WebKit scales by a second finger whatever `touch-action` says, unless its
 * touch is cancelled, and by `gesturestart` where the first was scrolling.
 * One finger is left alone, and scrolls.
 */
export function keepScale(page: EventTarget): () => void {
	const keep = (event: Event) => {
		const fingers = (event as TouchEvent).touches?.length ?? 2;
		if (event.cancelable && fingers > 1) event.preventDefault();
	};
	const kinds = ['touchstart', 'touchmove', 'gesturestart', 'gesturechange'];
	for (const kind of kinds) page.addEventListener(kind, keep, { passive: false });
	return () => {
		for (const kind of kinds) page.removeEventListener(kind, keep);
	};
}

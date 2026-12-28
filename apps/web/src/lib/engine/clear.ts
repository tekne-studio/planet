/**
 * The part of the page a panel leaves clear: over it, or beside it, whichever
 * is larger, and under the row across the top. What is seen is held there
 * (`Engine.set_clear`), so a panel over half a phone hides none of what it is for.
 */
import type { Clear } from './index';

export function clearOf([wide, tall]: readonly [number, number], panel: Pick<DOMRectReadOnly, 'left' | 'top' | 'right' | 'bottom'>, top: number): Clear {
	const parts: Clear[] = [
		[0, top, wide, panel.top],
		[0, top, panel.left, tall],
		[panel.right, top, wide, tall]
	];
	const size = ([left, over, right, under]: Clear) => Math.max(0, right - left) * Math.max(0, under - over);
	return parts.reduce((most, part) => (size(part) > size(most) ? part : most));
}

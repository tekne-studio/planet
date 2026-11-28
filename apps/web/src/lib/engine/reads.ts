// What a holder of the controls reads, as the engine says it by the
// controls' names, turned into what the row and the pad show.

import type { Control } from './controls';
import { WAY_KEYS, type Way } from './ways';

const BUTTONS = ['jump', 'sprint', 'start'] as const satisfies readonly Control[];

/**
 * What a holder is pressed by, from what it reads: a way up or down makes
 * the four ways the stick, left or right alone make `across`.
 */
export function pressedBy(reads: readonly string[]): Control[] {
	const ways = reads.filter((name): name is Way => name in WAY_KEYS);
	const steer: Control[] = ways.some((way) => way === 'up' || way === 'down') ? ['stick'] : ways.length > 0 ? ['across'] : [];
	return [...steer, ...BUTTONS.filter((button) => reads.includes(button))];
}

/**
 * What a touch screen's pad draws for `controls`: left and right alone
 * are steered as the four ways are, by the cross or the stick.
 */
export function padded(controls: readonly Control[]): Control[] {
	return controls.map((control) => (control === 'across' ? 'stick' : control));
}

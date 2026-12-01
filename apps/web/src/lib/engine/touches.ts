/**
 * The last fingers the page heard, by pointer id, for a readout: where each
 * went down, how often it moved and where it lifted or whether the browser
 * took it back. A finger with no end is one the page never heard lift, so
 * a photo of a phone's screen tells a touch the browser lost from one the
 * engine kept.
 */
export class Touches {
	readonly #kept: number;
	readonly #fingers = new Map<number, Touch>();

	constructor(kept = 6) {
		this.#kept = kept;
	}

	/** Hears a pointer's event; any but a finger's is let be. */
	hear(event: Pick<PointerEvent, 'type' | 'pointerId' | 'pointerType' | 'isPrimary' | 'target'>): void {
		if (event.pointerType !== 'touch') return;
		const id = event.pointerId;
		if (event.type === 'pointerdown') {
			this.#fingers.delete(id);
			this.#fingers.set(id, { id, primary: event.isPrimary, down: named(event.target), moves: 0, end: null });
			for (const old of this.#fingers.keys()) {
				if (this.#fingers.size <= this.#kept) break;
				this.#fingers.delete(old);
			}
			return;
		}
		const finger = this.#fingers.get(id);
		if (!finger || finger.end) return;
		if (event.type === 'pointermove') finger.moves += 1;
		else if (event.type === 'pointerup') finger.end = `up ${named(event.target)}`;
		else if (event.type === 'pointercancel') finger.end = 'cancelled';
	}

	/** A line a finger, the latest last: `5* canvas 12m up canvas`, a star on the first of its touch, `…` for one still down. */
	lines(): string[] {
		return [...this.#fingers.values()].map(
			(finger) => `${finger.id}${finger.primary ? '*' : ''} ${finger.down} ${finger.moves}m ${finger.end ?? '…'}`
		);
	}
}

interface Touch {
	id: number;
	primary: boolean;
	down: string;
	moves: number;
	end: string | null;
}

/** An element as a readout names it: its tag and its first class of its own, never a styling hash. */
function named(target: EventTarget | null): string {
	if (!target) return 'none';
	if (typeof Element === 'undefined' || !(target instanceof Element)) return 'window';
	const own = [...target.classList].find((name) => !name.startsWith('svelte-'));
	return own ? `${target.tagName.toLowerCase()}.${own}` : target.tagName.toLowerCase();
}

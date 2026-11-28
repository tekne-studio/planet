import type { HTMLAttributes, HTMLButtonAttributes } from 'svelte/elements';
import { SvelteMap } from 'svelte/reactivity';

/**
 * The keys that buttons on a touch screen press, by the name the web gives
 * each key. A finger holds the keys of the button it lands on until it
 * lifts or the page takes them: one for a button, none, one or two on a
 * cross, by where on it the finger is. Two fingers hold what both hold,
 * and a key two fingers hold goes up with the last. A finger that slides
 * onto another button that rolls lets the first go and holds the other, as
 * a thumb rolls across a game's A and B; off every button it keeps what it
 * held. On a cross it presses what is under it from the moment it lands
 * until it lifts, off the cross too: one that lands where nothing is
 * pressed, the cross's middle, presses as it moves off it. A press keeps
 * the focus where it was, so the canvas holds on to the finger on the
 * stick. A finger lifts wherever it is, off its button or off one gone,
 * and what is held when the buttons leave the screen is let go: no key
 * outlives its finger or its button.
 *
 * Every touch on the buttons is the page's alone: the phone never selects,
 * magnifies, calls out, zooms or scrolls for a finger there, nor takes the
 * finger away for it. A tap is heard as its finger lifts, since a touch the
 * page keeps makes no click.
 */
export class Fingers {
	/** The keys each finger holds, by the pointer it is; read where a button shows it held. */
	readonly #held = new SvelteMap<number, readonly string[]>();
	readonly #onkey: (code: string, down: boolean) => void;

	constructor(onkey: (code: string, down: boolean) => void) {
		this.#onkey = onkey;
	}

	/** A button that holds `code` while a finger is on it; one that `rolls` takes a finger sliding over from another that rolls. */
	hold(code: string, rolls = false): HTMLButtonAttributes {
		return {
			'data-key': code,
			'data-rolls': rolls || undefined,
			onpointerdown: (event) => {
				event.preventDefault();
				event.currentTarget.setPointerCapture(event.pointerId);
				this.#press(event.pointerId, [code]);
			},
			onpointermove: (event) => {
				if (!rolls || !this.#held.has(event.pointerId)) return;
				const under = document
					.elementFromPoint(event.clientX, event.clientY)
					?.closest<HTMLElement>('[data-rolls]');
				const next = under?.dataset.key;
				if (next && !this.#held.get(event.pointerId)?.includes(next))
					this.#press(event.pointerId, [next]);
			},
			oncontextmenu: (event) => event.preventDefault()
		};
	}

	/**
	 * An element whose keys a finger picks by where it is over it: `at`
	 * reads them from how far the finger is from its middle, right and
	 * down, in CSS pixels, on an element `size` across, as it lands and
	 * each time it moves.
	 */
	steer(
		at: (x: number, y: number, size: number) => readonly string[]
	): HTMLAttributes<HTMLElement> {
		const under = (event: PointerEvent & { currentTarget: EventTarget & HTMLElement }) => {
			const box = event.currentTarget.getBoundingClientRect();
			return at(
				event.clientX - (box.left + box.width / 2),
				event.clientY - (box.top + box.height / 2),
				box.width
			);
		};
		return {
			onpointerdown: (event) => {
				event.preventDefault();
				event.currentTarget.setPointerCapture(event.pointerId);
				this.#press(event.pointerId, under(event));
			},
			onpointermove: (event) => {
				if (this.#held.has(event.pointerId)) this.#press(event.pointerId, under(event));
			},
			oncontextmenu: (event) => event.preventDefault()
		};
	}

	/** A button that presses `code` once, as a tap. */
	tap(code: string): HTMLButtonAttributes {
		return this.tapped(() => {
			this.#onkey(code, true);
			this.#onkey(code, false);
		});
	}

	/**
	 * A button that does `done` once a finger that landed on it lifts over
	 * it; one that slid off first does nothing. While a finger is down on
	 * it, it says so by `data-down`, since a touch the page keeps is never
	 * `:active`.
	 */
	tapped(done: () => void): HTMLButtonAttributes {
		const landed = new Set<number>();
		/** Lets the finger go, and says whether it was one that landed here. */
		const lift = (event: PointerEvent & { currentTarget: EventTarget & HTMLElement }) => {
			const was = landed.delete(event.pointerId);
			event.currentTarget.toggleAttribute('data-down', landed.size > 0);
			return was;
		};
		return {
			onpointerdown: (event) => {
				event.preventDefault();
				event.currentTarget.setPointerCapture(event.pointerId);
				landed.add(event.pointerId);
				event.currentTarget.toggleAttribute('data-down', true);
			},
			onpointerup: (event) => {
				const box = event.currentTarget.getBoundingClientRect();
				const x = event.clientX - box.left;
				const y = event.clientY - box.top;
				if (lift(event) && x >= 0 && x <= box.width && y >= 0 && y <= box.height) done();
			},
			onpointercancel: lift,
			oncontextmenu: (event) => event.preventDefault()
		};
	}

	/** Whether a finger holds `code`: its button shows it held. */
	holds(code: string): boolean {
		for (const held of this.#held.values()) if (held.includes(code)) return true;
		return false;
	}

	/**
	 * Keeps every touch that lands in `buttons` from the phone, hears
	 * fingers lift while they are on the screen, and lets every key go when
	 * they leave: an attachment's.
	 *
	 * Only a touch cancelled as it starts is the page's alone: neither
	 * `touch-action` nor `user-select` stops a phone's long press, its
	 * second finger or its magnifier, and a pointer cancelled cancels only
	 * the mouse's events. Svelte hears touches passively, so the cancel is
	 * a listener of its own. A finger the browser still takes, the system's
	 * gesture over the page, comes as `pointercancel`, which lets go what it
	 * held as a lift does; the next touch is heard afresh.
	 */
	listen(buttons: EventTarget): () => void {
		const keep = (event: Event) => {
			if (event.cancelable) event.preventDefault();
		};
		const lift = (event: PointerEvent) => this.#lift(event.pointerId);
		buttons.addEventListener('touchstart', keep, { passive: false });
		window.addEventListener('pointerup', lift);
		window.addEventListener('pointercancel', lift);
		return () => {
			buttons.removeEventListener('touchstart', keep);
			window.removeEventListener('pointerup', lift);
			window.removeEventListener('pointercancel', lift);
			const codes = new Set([...this.#held.values()].flat());
			this.#held.clear();
			for (const code of codes) this.#onkey(code, false);
		};
	}

	/** The new keys go down before the old ones go up, so a roll never leaves a frame with neither. A finger is held even where it presses nothing, so its moves are heard. */
	#press(finger: number, codes: readonly string[]) {
		const was = this.#held.get(finger);
		if (was && was.length === codes.length && was.every((code) => codes.includes(code))) return;
		for (const code of codes) if (!this.holds(code)) this.#onkey(code, true);
		this.#held.set(finger, codes);
		this.#letGo(was ?? []);
	}

	#lift(finger: number) {
		const was = this.#held.get(finger);
		if (was === undefined) return;
		this.#held.delete(finger);
		this.#letGo(was);
	}

	#letGo(codes: readonly string[]) {
		for (const code of codes) if (!this.holds(code)) this.#onkey(code, false);
	}
}

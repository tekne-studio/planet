/**
 * The pictures of a space on their way to its owner's list. One nobody
 * answered for is sent again, each time after longer, as a save is, and a newer
 * one takes its place. One that does not go is said, and waits to be sent.
 */
import { Refused } from './instance';

/** What is waited after each picture with no answer: past the last, it is said. */
export const AGAIN_MS = [5_000, 15_000, 60_000] as const;

/** The refusals another try can change. */
const PASSING = ['unreachable', 'unavailable', 'bucket_down'];

export class Portraits {
	/** The last picture handed over, until it is kept. */
	#last: Blob | null = null;

	/** `say` hears whether a picture is left that did not go. */
	constructor(
		readonly send: (picture: Blob) => Promise<void>,
		readonly say: (left: boolean) => void,
		readonly wait: (ms: number) => Promise<unknown> = (ms) => new Promise((done) => setTimeout(done, ms))
	) {}

	/** Sends a picture, in place of any on its way. */
	async take(picture: Blob): Promise<void> {
		this.#last = picture;
		this.say(false);
		for (const ms of [...AGAIN_MS, null]) {
			const why = await this.send(picture).then(
				() => null,
				(error: unknown) => (error instanceof Refused ? error.code : '')
			);
			if (this.#last !== picture) return;
			if (why === null) return void (this.#last = null);
			if (ms === null || !PASSING.includes(why)) return this.say(true);
			await this.wait(ms);
			if (this.#last !== picture) return;
		}
	}

	/** Sends the one left, at the person's word. */
	again(): void {
		if (this.#last) void this.take(this.#last);
	}

	/** Lets the one left go. */
	drop(): void {
		this.#last = null;
		this.say(false);
	}
}

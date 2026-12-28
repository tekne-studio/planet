/**
 * When a space saves itself: a little after the last change, and no later
 * than so long after the first while someone goes on building; at once when
 * asked. One save at a time, and what changes meanwhile waits for the next.
 *
 * What stands is known by a mark, the same again for the same build, so a
 * change taken back is saved already. A save nobody answered is tried again,
 * each time after longer; one refused waits for the next change; and one that
 * would be written over another's, or that can be saved from here no more,
 * waits for the person.
 */

/** How long after the last change a save goes, milliseconds. */
export const REST_MS = 3_000;
/** The longest a change waits while others go on coming. */
export const LONGEST_MS = 20_000;
/** What is waited after each save with no answer, the last again. */
export const AGAIN_MS = [5_000, 15_000, 60_000] as const;

/**
 * Where a space stands: `kept`; `saving`, from its first change on; `unheard`,
 * nobody answered and it is tried again; `refused`, by `why`; `held`, by
 * `why`, until the person says.
 */
export type Standing = { is: 'kept' | 'saving' | 'unheard' } | { is: 'refused' | 'held'; why: string };

/** The refusals no other try from here changes: another saved it, the page's pass ended, or it is gone. */
const HELD = ['changed', 'expired', 'invalid', 'forbidden', 'not_found'];

type Timer = ReturnType<typeof setTimeout>;
type Clock = { now: () => number; after: (ms: number, run: () => void) => Timer; drop: (timer: Timer) => void };

const real: Clock = { now: () => Date.now(), after: (ms, run) => setTimeout(run, ms), drop: (timer) => clearTimeout(timer) };

export class Saver {
	#stands = '';
	#kept: string | null = null;
	#first: number | null = null;
	#timer: Timer | undefined;
	#under: Promise<void> | null = null;
	#tries = 0;
	#standing: Standing = { is: 'kept' };

	/**
	 * `save` keeps what stands and answers its mark, or throws an error whose
	 * message is the refusal's code; `asked` is whether a person waits for it.
	 * `say` hears where it stands, whenever that changes.
	 */
	constructor(
		readonly save: (asked: boolean) => Promise<string>,
		readonly say: (standing: Standing) => void,
		readonly clock: Clock = real
	) {}

	/** Whether all that stands is kept. */
	get done(): boolean {
		return this.#kept === this.#stands;
	}

	/** Whether a save is on its way: what changed since waits for it. */
	get under(): boolean {
		return this.#under !== null;
	}

	/** What stands is what is kept, as it was opened. */
	opened(mark: string): void {
		[this.#stands, this.#kept, this.#first, this.#tries] = [mark, mark, null, 0];
		this.#rest();
		this.#say({ is: 'kept' });
	}

	/** Something else stands now. */
	changed(mark: string): void {
		if (mark === this.#stands) return;
		this.#stands = mark;
		if (this.#standing.is === 'held' || this.#under) return;
		if (this.done) {
			this.#first = null;
			this.#rest();
			return this.#say({ is: 'kept' });
		}
		// what is tried again already keeps its pace, however much is built meanwhile
		if (this.#standing.is === 'unheard') return;
		this.#wait();
		if (this.#standing.is === 'kept') this.#say({ is: 'saving' });
	}

	/** Saves now what is not kept, and answers whether all is. `asked` is a person's own click. */
	async now(asked = false): Promise<boolean> {
		while (this.#under) await this.#under;
		if (this.#standing.is === 'held') return false;
		if (!this.done) await this.#run(asked);
		return this.done;
	}

	/** What held it was settled: what stands is saved. */
	resume(): Promise<boolean> {
		if (this.#standing.is === 'held') this.#say({ is: 'saving' });
		return this.now(true);
	}

	stop(): void {
		this.#rest();
		this.#standing = { is: 'held', why: '' };
	}

	#wait() {
		const now = this.clock.now();
		this.#first ??= now;
		this.#after(Math.min(REST_MS, this.#first + LONGEST_MS - now));
	}

	#after(ms: number) {
		this.#rest();
		this.#timer = this.clock.after(Math.max(0, ms), () => void this.now());
	}

	#rest() {
		if (this.#timer !== undefined) this.clock.drop(this.#timer);
		this.#timer = undefined;
	}

	#run(asked: boolean): Promise<void> {
		this.#rest();
		this.#first = null;
		this.#say({ is: 'saving' });
		const under = this.save(asked).then(
			(mark) => {
				this.#under = null;
				[this.#kept, this.#tries] = [mark, 0];
				if (this.done) return this.#say({ is: 'kept' });
				this.#wait();
			},
			(error: unknown) => {
				this.#under = null;
				this.#fail(error instanceof Error ? error.message : '');
			}
		);
		return (this.#under = under);
	}

	#fail(why: string) {
		if (HELD.includes(why)) return this.#say({ is: 'held', why });
		if (why !== 'unreachable' && why !== 'unavailable' && why !== 'bucket_down') return this.#say({ is: 'refused', why });
		this.#say({ is: 'unheard' });
		this.#after(AGAIN_MS[Math.min(this.#tries++, AGAIN_MS.length - 1)]!);
	}

	#say(standing: Standing) {
		this.#standing = standing;
		this.say(standing);
	}
}

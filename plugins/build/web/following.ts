/**
 * The files of a build that was kept, sent to the world a few at a time, the
 * smallest first among those that are here, each said as it is there so the
 * item it shows may land. A world that cannot be reached or cannot keep a
 * file now is asked again, for a while. What will not go is set aside, and
 * the others go on.
 */
import { Refused } from '$lib/instance';
import type { Seam } from '$lib/plugins/plugin';
import { sendOne, type Along, type Carried } from './file';

/** How the files following are doing. */
export interface Follow {
	/** How many follow, and how many of those the world holds by now. */
	count: number;
	come: number;
	/** Whether they stopped with some still lacking. */
	stopped: boolean;
	/** Whether trying again may bring them: not the ones the world refused, nor those of a build that stopped coming. */
	again: boolean;
}

/** How long each try after a failed one waits, in milliseconds. After the last, it is for the person to ask. */
const WAITS_MS = [1000, 2000, 4000, 8000, 15_000, 30_000];

/** How many go at once: as many as a world hands on to its host. */
const AT_ONCE = 2;

const later = (ms: number) => new Promise<void>((go) => setTimeout(go, ms));

/** What a code says: this file will not go, none goes until the person asks again, or not now. */
function meaning(code: string): 'never' | 'stop' | 'later' {
	if (code === 'key' || code === 'level') return 'stop';
	return code === 'unreachable' || code === 'not_now' || code === 'full' ? 'later' : 'never';
}

export class Following {
	#left = new Map<string, Carried>();
	/** Those on their way now. */
	readonly #under = new Set<string>();
	/** Those that will not go. */
	#aside = new Set<string>();
	#done: (() => void)[] = [];
	#count = 0;
	#going = false;
	/** One failed for now: no other sets out until its wait is over. */
	#resting = false;
	/** How many tries in a row failed. */
	#failed = 0;
	#over = false;

	constructor(
		private readonly seam: Pick<Seam, 'holds' | 'bring' | 'upload'>,
		/** The world holds this file. */
		private readonly onhere: (name: string) => void,
		private readonly onchange: (now: Follow | null) => void = () => {},
		private readonly wait: (ms: number) => Promise<void> = later
	) {}

	/** How they are doing, null when nothing follows. */
	get now(): Follow | null {
		const lack = this.#left.size + this.#aside.size;
		if (lack === 0) return null;
		return { count: this.#count, come: this.#count - lack, stopped: !this.#going, again: this.#left.size > 0 };
	}

	/** Sends these too. `done` is called once nothing more is read of them. */
	add(along: Along, done: () => void = () => {}): void {
		// What was set aside before was told: a new build counts anew.
		if (this.#left.size === 0) this.#clear();
		for (const [name, file] of along) {
			if (!this.#left.has(name) && !this.#aside.delete(name)) this.#count++;
			this.#left.set(name, file);
		}
		this.#done.push(done);
		this.again();
	}

	/** Goes on with what a stop left. */
	again(): void {
		if (this.#going) return;
		this.#going = true;
		this.#failed = 0;
		this.#tell();
		this.#fill();
	}

	/** Sends only these from here on: the others are wanted no more. */
	only(names: ReadonlySet<string>): void {
		for (const name of [...this.#left.keys(), ...this.#aside]) {
			if (names.has(name)) continue;
			this.#left.delete(name);
			this.#aside.delete(name);
			this.#count--;
		}
		if (!this.#going) this.#fill();
		this.#tell();
	}

	/** Lets go of what did not come. */
	dismiss(): void {
		this.only(new Set());
	}

	/** Sends no more: the page goes. */
	stop(): void {
		this.#over = true;
		this.#release();
	}

	/** Has as many go as may, and ends once none is left. */
	#fill(): void {
		while (this.#going && !this.#resting && this.#under.size < AT_ONCE) {
			const next = this.#next();
			if (!next) break;
			void this.#send(...next);
		}
		if (this.#left.size > 0 || this.#under.size > 0) return;
		const went = this.#going;
		this.#going = false;
		this.#release();
		if (went) this.#tell();
	}

	async #send(name: string, file: Carried): Promise<void> {
		this.#under.add(name);
		const failed = this.#failed;
		const code = await sendOne(this.seam, name, file).then(
			() => null,
			(error: unknown) => (error instanceof Refused ? error.code : 'unreachable')
		);
		this.#under.delete(name);
		if (this.#over) return;
		const means = code === null ? 'here' : meaning(code);
		if (means === 'here' || means === 'never') {
			this.#failed = 0;
			// Wanted no more while it went, it is nobody's.
			if (this.#left.delete(name)) {
				if (means === 'never') this.#aside.add(name);
				else this.onhere(name);
				this.#tell();
			}
		} else if (means === 'stop' || failed === WAITS_MS.length) {
			this.#going = false;
			this.#tell();
		} else if (failed === this.#failed) {
			// Two that set out together and failed are one failure.
			this.#resting = true;
			await this.wait(WAITS_MS[this.#failed++]!);
			this.#resting = false;
			if (this.#over) return;
		}
		this.#fill();
	}

	/** The next to go: the smallest of those here or with the host, else the first to come, which is the first of its build. */
	#next(): [string, Carried] | undefined {
		const left = [...this.#left].filter(([name]) => !this.#under.has(name));
		const here = left.filter(([, file]) => file.pass || file.here());
		return here.length > 0 ? here.reduce((least, one) => (one[1].bytes < least[1].bytes ? one : least)) : left[0];
	}

	#clear(): void {
		this.#count = 0;
		this.#aside.clear();
	}

	#release(): void {
		for (const done of this.#done.splice(0)) done();
	}

	#tell(): void {
		if (!this.#over) this.onchange(this.now);
	}
}

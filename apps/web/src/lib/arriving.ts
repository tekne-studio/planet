/**
 * A file read before all of it is here: some bytes of it are asked for, and
 * given once they have come. A file from the disk is one that is here whole,
 * so what reads the one reads the other.
 */
import { Refused } from './instance';

export interface Source {
	/** The bytes of the whole file. */
	readonly size: number;
	/** The bytes from the first to before the second. Throws a `Refused`, `unreachable`, when they are not to come. */
	read(from: number, to: number): Promise<Blob>;
	/** Whether every byte before one is here, and reading them waits on nothing. */
	has(to: number): boolean;
	/** Nothing more of it is wanted: what is still on its way stops. */
	leave(): void;
	/** What has the world take its files from its host, unread here; none for a file nobody else has. */
	readonly pass?: string;
}

/** A file that is here whole. */
export const whole = (file: Blob): Source => ({ size: file.size, read: async (from, to) => file.slice(from, to), has: () => true, leave: () => {} });

/** A file on its way: what arrives is added in order, until it is all here or no more is to come. */
export class Arriving implements Source {
	#parts: { at: number; bytes: Blob }[] = [];
	#here = 0;
	#over = false;
	#waiting: { to: number; go: () => void }[] = [];

	constructor(
		readonly size: number,
		private readonly onleave: () => void = () => {}
	) {}

	/** Whether nothing more of it is to come: it is all here, was lost on the way, or is not wanted. */
	get over(): boolean {
		return this.#over;
	}

	/** Adds the next bytes. More than the file said it holds is no such file, and it is lost. */
	add(bytes: ArrayBuffer): void {
		if (this.#over) return;
		if (this.#here + bytes.byteLength > this.size) return this.end();
		// A blob, so a browser may keep what came out of its memory.
		this.#parts.push({ at: this.#here, bytes: new Blob([bytes]) });
		this.#here += bytes.byteLength;
		if (this.#here === this.size) this.#over = true;
		this.#wake();
	}

	/** No more of it is to come. */
	end(): void {
		this.#over = true;
		this.#wake();
	}

	has(to: number): boolean {
		return this.#here >= Math.min(to, this.size);
	}

	leave(): void {
		if (this.#over) return;
		this.end();
		this.onleave();
	}

	async read(from: number, to: number): Promise<Blob> {
		const last = Math.min(to, this.size);
		if (this.#here < last && !this.#over) await new Promise<void>((go) => this.#waiting.push({ to: last, go }));
		if (this.#here < last) throw new Refused('unreachable');
		const within = this.#parts.filter(({ at, bytes }) => at < last && at + bytes.size > from);
		const first = within[0]?.at ?? 0;
		return new Blob(within.map(({ bytes }) => bytes)).slice(from - first, last - first);
	}

	#wake(): void {
		const ready = this.#waiting.filter(({ to }) => this.#over || to <= this.#here);
		this.#waiting = this.#waiting.filter((one) => !ready.includes(one));
		for (const { go } of ready) go();
	}
}

/** A file of which the first bytes are here, and the rest is asked for as it is read. */
export class Asked implements Source {
	#over = false;
	#waiting = new Map<number, (bytes: Blob | null) => void>();

	constructor(
		readonly size: number,
		private readonly head: Blob,
		readonly pass: string,
		private readonly ask: (from: number, to: number) => void,
		private readonly onleave: () => void = () => {}
	) {}

	/** Whether nothing more of it is to come. */
	get over(): boolean {
		return this.#over;
	}

	/** What was asked from a byte on: null when it cannot be had. */
	answer(from: number, bytes: ArrayBuffer | null): void {
		this.#waiting.get(from)?.(bytes && new Blob([bytes]));
		this.#waiting.delete(from);
	}

	/** No more of it is to come. */
	end(): void {
		this.#over = true;
		for (const from of [...this.#waiting.keys()]) this.answer(from, null);
	}

	has(to: number): boolean {
		return Math.min(to, this.size) <= this.head.size;
	}

	leave(): void {
		if (this.#over) return;
		this.end();
		this.onleave();
	}

	async read(from: number, to: number): Promise<Blob> {
		const last = Math.min(to, this.size);
		if (last <= this.head.size) return this.head.slice(from, last);
		const bytes = this.#over
			? null
			: await new Promise<Blob | null>((go) => {
					this.#waiting.set(from, go);
					this.ask(from, last);
				});
		if (bytes?.size !== last - from) throw new Refused('unreachable');
		return bytes;
	}
}

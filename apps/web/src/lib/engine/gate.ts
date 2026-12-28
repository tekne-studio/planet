/**
 * What the page asks of the engine goes through here, so an engine that has
 * ended is asked nothing more: it would answer with an error, or not at all.
 * The engine says that it ended (`end`); an ask it ended on throws a trap,
 * whose cause the console has already, so the ask gives `otherwise` too. An
 * error of an engine that lives is the asker's.
 */
export class Gate {
	#ended = false;
	readonly #told: () => void;

	/** `told` hears, once, that the engine ended. */
	constructor(told: () => void) {
		this.#told = told;
	}

	end() {
		if (this.#ended) return;
		this.#ended = true;
		this.#told();
	}

	/** What the engine answers, or `otherwise` once it has ended. */
	ask<T>(call: () => T, otherwise: T): T {
		if (this.#ended) return otherwise;
		try {
			return call();
		} catch (error) {
			if (this.#ended) return otherwise;
			throw error;
		}
	}

	/** `call`, for as long as the engine lives. */
	quiet<A extends unknown[]>(call: (...asked: A) => void): (...asked: A) => void {
		return (...asked) => this.ask(() => call(...asked), undefined);
	}
}

/**
 * A visit: a space its owner published, looked at and walked by anyone. mundos
 * opens it, `/alone?visit=<id>#visit=<pass>`, with an account or none: the pass
 * looks at this one space and does nothing more, and mundos reads what is
 * published again at each call, so one taken out opens no more.
 */
import type { Light } from './engine/protocol';
import { Refused } from './instance';

/** What the address asks for: a published space, and the pass it was opened with, null on a page that has none. */
export function visiting(address: { search: string; hash: string }): { id: string; pass: string | null } | null {
	const id = new URLSearchParams(address.search).get('visit');
	if (!id || !/^[a-z0-9]+$/.test(id)) return null;
	return { id, pass: /^#visit=([\w.-]+)$/.exec(address.hash)?.[1] ?? null };
}

/** The address of a visit, with no pass in it. */
export const visitOf = (id: string) => `/alone?visit=${id}`;

/** Where mundos opens a published space, which is its link: it says so where there is none. */
export const linkOf = (mundos: string, id: string) => `${mundos}/s/${id}`;

/** Who published a space, as mundos says it. */
export interface Author {
	/** Empty for one with no name. */
	name: string;
	/** Where the picture of their avatar is read; empty for none. */
	face: string;
}

/** How long mundos has to answer, but for a whole build. */
const ANSWER_MS = 20_000;

export class Visit {
	private constructor(
		readonly mundos: string,
		readonly id: string,
		readonly pass: string,
		readonly name: string,
		readonly author: Author,
		/** The light it was published in. */
		readonly light: Light
	) {}

	/** Opens a visit. Throws a `Refused`: `not_found` for one that is not published, `expired` or `invalid` for the pass, `unreachable`. */
	static async open(mundos: string, id: string, pass: string): Promise<Visit> {
		const { name, author, light } = await (await ask(mundos, id, pass)).json();
		return new Visit(mundos, id, pass, name, author, light === 'night' ? light : 'day');
	}

	/** Its build whole, as it was published. */
	async file(): Promise<Blob> {
		return (await ask(this.mundos, this.id, this.pass, '/file')).blob();
	}

	/** Whether it was taken back since it was opened; with no answer, nobody knows, and it did not. */
	gone(): Promise<boolean> {
		return ask(this.mundos, this.id, this.pass).then(
			() => false,
			(error) => error instanceof Refused && error.code === 'not_found'
		);
	}

	/** Where the published spaces are listed. */
	get list(): string {
		return `${this.mundos}/explore/spaces`;
	}
}

async function ask(mundos: string, id: string, pass: string, path = ''): Promise<Response> {
	const answer = await fetch(`${mundos}/api/published/${id}${path}`, {
		headers: { authorization: `Bearer ${pass}` },
		signal: path ? undefined : AbortSignal.timeout(ANSWER_MS)
	}).catch(() => null);
	if (answer?.ok) return answer;
	const code = (await answer?.json().catch(() => null))?.error;
	throw new Refused(typeof code === 'string' ? code : 'unreachable');
}

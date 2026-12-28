/**
 * A space: a build its owner keeps in mundos, opened on the page that shows a
 * file alone, at the address of an instance that serves spaces and no world.
 * mundos opens it, `/alone?space=<id>#space=<pass>`: the pass speaks for the
 * owner on this one space, stays in this page's memory, and a page with none
 * goes back to mundos for one. A space is kept in pieces, each file by the
 * hash of its bytes, so a save sends what mundos does not hold yet.
 *
 * It saves itself, so what each session is about to replace is set aside in
 * mundos: a session is one opening of the page, by a random id its saves say.
 */
import type { Light } from './engine/protocol';
import { hashOf } from './files';
import { Refused } from './instance';
import { linkOf } from './visit';

/** What the address asks for: a space, and the pass it was opened with, null on a page that has none. */
export interface Asked {
	id: string;
	pass: string | null;
}

export function asked(address: { search: string; hash: string }): Asked | null {
	const id = new URLSearchParams(address.search).get('space');
	if (!id || !/^[a-z0-9]+$/.test(id)) return null;
	return { id, pass: /^#space=([\w.-]+)$/.exec(address.hash)?.[1] ?? null };
}

/** The address of a space, with no pass in it. */
export const addressOf = (id: string) => `/alone?space=${id}`;

/** Where mundos opens a space: signed in, one comes back with a pass. */
export const doorOf = (mundos: string, id: string) => `${mundos}/spaces/${id}/open`;

/** Where mundos hands a page of a space a new pass, in a tab of its own. */
const againOf = (mundos: string, id: string) => `${mundos}/spaces/${id}/again`;

/** The pass handed to a page of this space; null for anything else a window can say. */
export function readPass(data: unknown, id: string): string | null {
	const said = data as { type?: unknown; space?: unknown; pass?: unknown } | null;
	if (typeof said !== 'object' || said?.type !== 'pass' || said.space !== id) return null;
	return typeof said.pass === 'string' && /^[\w.-]+$/.test(said.pass) ? said.pass : null;
}

/** The mundos whose spaces this instance serves, null for one that holds a world. */
export async function mundosOf(): Promise<string | null> {
	const said = await fetch('/api/spaces').then(
		(answer) => (answer.ok ? answer.json() : null),
		() => null
	);
	return typeof said?.mundos === 'string' ? said.mundos : null;
}

/** What a build is saved as: its head, and each file it shows by its name. */
export interface Saving {
	head: Blob;
	files: ReadonlyMap<string, Blob>;
}

/** The space that leaves for one saved past its account's limit, as mundos listed it. */
export interface Over {
	id: string;
	seen: string;
}

/** What a person answers when a save meets the limit: the space that leaves, a file in its place, or back to building. */
export type Choice = Over | 'file' | 'back';

/** What mundos says of a space as it is kept. */
type Said = { name: string; manifest: string; cover: boolean; light?: string; published?: Published | null };

/** What visitors see of a space, or the reason an administrator took it out. */
type Published = { name: string; manifest: string; light: string; removed: string };

/** Who sees a space: `ahead` is published, and changed since. */
export type Place = { is: 'private' | 'published' | 'ahead' } | { is: 'removed'; why: string };

/** What another page saved of a space, and to go on from it. */
export interface Elsewhere {
	file: Blob;
	take(): void;
}

/** What a space was before a session changed it: when it was that, and a picture of it. */
export interface Before {
	id: string;
	saved: string;
	/** Reads its picture; null for one with none, or none that can be read now. */
	picture(): Promise<Blob | null>;
}

/** How long a call waits for its answer, and how slow a network may be for what it sends: 50 KB a second. */
const ANSWER_MS = 20_000;
const SLOWEST = 50;

/** The most a page being closed may still send, by the browser's own rule, less what the call says of itself. */
export const PARTING_BYTES = 60_000;

const anyId = () => [...crypto.getRandomValues(new Uint8Array(12))].map((byte) => byte.toString(16).padStart(2, '0')).join('');

export class Space {
	name = '';
	/** The light it opens in, as its owner last saved it. */
	light: Light = 'day';
	/** Whether it has a picture on the list. */
	pictured = false;
	/** The manifest it was opened from or last saved as: a save over another is refused. */
	#manifest = '';
	#published: Published | null = null;
	/** What was sent and nobody answered: found there later, it is this page's own save. */
	readonly #unheard = new Set<string>();
	#session = anyId();

	private constructor(
		readonly mundos: string,
		readonly id: string,
		public pass: string
	) {}

	/** Opens a space. Throws a `Refused`: `expired` or `invalid` for the pass, `not_found`, `unreachable`. */
	static async open(mundos: string, id: string, pass: string): Promise<Space> {
		const space = new Space(mundos, id, pass);
		space.#take(await space.#kept());
		return space;
	}

	async #kept(): Promise<Said> {
		return (await this.#ask(`/${this.id}`)).json();
	}

	/** This page goes on from what was kept then. */
	#take({ name, manifest, cover, light, published }: Said): void {
		this.#published = published ?? null;
		[this.name, this.#manifest, this.pictured, this.light] = [name, manifest, cover, light === 'night' ? light : 'day'];
	}

	/**
	 * What another tab or device saved since, null when what is kept is this
	 * page's own: its build, and `take`, which has this page go on from it.
	 */
	async elsewhere(): Promise<Elsewhere | null> {
		const said = await this.#theirs();
		return said && { file: await (await this.#ask(`/${this.id}/file`)).blob(), take: () => this.#take(said) };
	}

	async #theirs(): Promise<Said | null> {
		const said = await this.#kept();
		if (this.#unheard.has(said.manifest)) this.#manifest = said.manifest;
		return said.manifest === this.#manifest ? null : said;
	}

	/** Goes on from here over what was saved elsewhere, which is set aside by the next save. */
	async overtake(): Promise<void> {
		this.#manifest = (await this.#kept()).manifest;
		this.anew();
	}

	/** What comes next is another session: its first save sets aside what is kept. */
	anew(): void {
		this.#session = anyId();
	}

	/** What it was before its last sessions, the last first. */
	async before(): Promise<Before[]> {
		const { versions } = await (await this.#ask(`/${this.id}/versions`)).json();
		return (versions as { id: string; saved: string; cover: string }[]).map(({ id, saved, cover }) => ({
			id,
			saved,
			picture: async () =>
				cover
					? this.#ask(`/${this.id}/versions/${id}/cover`).then(
							(answer) => answer.blob(),
							() => null
						)
					: null
		}));
	}

	/** Makes it what it was again, and what it is now is set aside in its place. */
	async back(version: string): Promise<void> {
		await this.#ask(`/${this.id}/versions`, 'POST', JSON.stringify({ version, from: this.#manifest }), 'application/json');
		this.#take(await this.#kept());
	}

	/** Who sees it, of what is saved here. */
	get place(): Place {
		const shown = this.#published;
		if (!shown) return { is: 'private' };
		if (shown.removed) return { is: 'removed', why: shown.removed };
		const same = shown.name === this.name && shown.manifest === this.#manifest && shown.light === this.light;
		return { is: same ? 'published' : 'ahead' };
	}

	/** Publishes it as it is saved here: what another page saved since is refused, `changed`. */
	async publish(): Promise<void> {
		const [name, manifest, light] = [this.name, this.#manifest, this.light];
		await this.#settle('POST', JSON.stringify({ from: manifest }));
		this.#published = { name, manifest, light, removed: '' };
	}

	/** Makes it private, at once. */
	async unpublish(): Promise<void> {
		await this.#settle('DELETE');
		this.#published = null;
	}

	/** Refused as `removed`, an administrator took it out while this page was open, and the reason is read. */
	async #settle(method: string, body?: string): Promise<void> {
		await this.#ask(`/${this.id}/publish`, method, body, 'application/json').catch(async (error: Refused) => {
			if (error.code === 'removed') this.#published = (await this.#kept()).published ?? null;
			throw error;
		});
	}

	/** The link a visitor opens it by. */
	get link(): string {
		return linkOf(this.mundos, this.id);
	}

	/** Where a person's spaces are listed. */
	get list(): string {
		return `${this.mundos}/spaces`;
	}

	/** Its build whole, as it is kept; null for one never saved. */
	async file(): Promise<Blob | null> {
		return this.#manifest ? (await this.#ask(`/${this.id}/file`)).blob() : null;
	}

	/** Names it, and answers the name as mundos keeps it. A first name may meet the account's limit, as a save does. */
	async rename(name: string, choose: (full: object) => Promise<Choice>): Promise<string> {
		let over: Over | undefined;
		for (;;) {
			const answer = await this.#ask(`/${this.id}`, 'PATCH', JSON.stringify({ name, over }), 'application/json');
			const named: { name?: string; full?: object } = await answer.json();
			if (named.full) {
				const chosen = await choose(named.full);
				if (typeof chosen === 'string') throw new Refused(chosen);
				over = chosen;
				continue;
			}
			return (this.name = named.name ?? '');
		}
	}

	/**
	 * Saves it, to open in this light: what mundos lacks is sent, and then it is kept. Past the
	 * account's limit nothing is sent, and `choose` is asked with what mundos
	 * said of it. Throws `changed` when it was saved from elsewhere since, and
	 * what was chosen when that is no space. `sending` hears how many bytes are
	 * left to send, 0 for none.
	 */
	async save({ head, files }: Saving, light: Light, choose: (full: object) => Promise<Choice>, sending: (left: number) => void = () => {}): Promise<void> {
		let over = '';
		for (;;) {
			const answer = await this.#ask(`/${this.id}/save?from=${this.#manifest}&light=${light}&session=${this.#session}${over}`, 'POST', head).catch(async (error: Refused) => {
				// It may have been kept, and the answer lost on its way.
				if (error.code === 'unreachable') this.#unheard.add(`${await hashOf(head)}.manifest`);
				if (error.code !== 'changed' || (await this.#theirs())) throw error;
				return null;
			});
			if (!answer) continue;
			const kept: { manifest?: string; missing?: string[]; full?: object } = await answer.json();
			if (kept.manifest) {
				this.#manifest = kept.manifest;
				this.#unheard.clear();
				return;
			}
			if (kept.full) {
				const chosen = await choose(kept.full);
				if (typeof chosen === 'string') throw new Refused(chosen);
				over = `&over=${chosen.id}&seen=${chosen.seen}`;
				continue;
			}
			if (!kept.missing?.length) throw new Refused('unreachable');
			const pieces = kept.missing.map((name) => {
				const file = files.get(name);
				if (!file) throw new Refused('damaged');
				return { name, file };
			});
			let left = pieces.reduce((sum, { file }) => sum + file.size, 0);
			try {
				for (const { name, file } of pieces) {
					sending(left);
					await this.#ask(`/pieces/${name}`, 'PUT', file);
					left -= file.size;
				}
			} finally {
				sending(0);
			}
		}
	}

	/**
	 * Asks for a new pass in the place of one that ran out, from a tab of
	 * mundos, where the person is signed in or signs in. Within a click, or
	 * the browser opens none. Whether it came before the tab was closed.
	 */
	renew(): Promise<boolean> {
		const tab = window.open(againOf(this.mundos, this.id));
		return new Promise((done) => {
			const end = (came: boolean) => {
				clearInterval(closed);
				window.removeEventListener('message', hear);
				done(came);
			};
			const hear = (event: MessageEvent) => {
				const pass = event.source === tab && event.origin === new URL(this.mundos).origin && readPass(event.data, this.id);
				if (!pass) return;
				this.pass = pass;
				end(true);
			};
			// Its last word may come as it closes: it is given a turn.
			const closed = setInterval(() => (!tab || tab.closed) && setTimeout(() => end(false), 200), 500);
			window.addEventListener('message', hear);
		});
	}

	/** Keeps a picture of it, for the list. */
	async cover(picture: Blob): Promise<void> {
		await this.#ask(`/${this.id}/cover`, 'PUT', picture);
	}

	async #ask(path: string, method = 'GET', body?: BodyInit, type = 'application/octet-stream'): Promise<Response> {
		const headers: Record<string, string> = { authorization: `Bearer ${this.pass}` };
		if (body !== undefined) headers['content-type'] = type;
		const bytes = body instanceof Blob ? body.size : 0;
		// A whole build is read for as long as it takes; anything else is answered, or is not heard.
		const signal = path.endsWith('/file') ? undefined : AbortSignal.timeout(ANSWER_MS + bytes / SLOWEST);
		// A small save goes on its way though the page is closed meanwhile. It alone: what a page may leave behind is one sum.
		const keepalive = path.includes('/save?') && bytes <= PARTING_BYTES;
		const answer = await fetch(`${this.mundos}/api/spaces${path}`, { method, headers, body, signal, keepalive }).catch(() => null);
		if (answer?.ok) return answer;
		// Cut by the server before the app read it.
		if (answer?.status === 413) throw new Refused('large_file');
		const code = (await answer?.json().catch(() => null))?.error;
		throw new Refused(typeof code === 'string' ? code : 'unreachable');
	}
}

/** The longest side a cover is drawn at: twice a card of the list. */
const COVER = 960;

/**
 * What a canvas shows now, as a picture. Read in the frame it is drawn in,
 * after the engine draws: a canvas of the GPU keeps nothing for later. Null
 * when the browser gives none. `show` may have it hold another view while it
 * is copied: a build is known by what it is from out of it (`portrait`).
 */
export function pictureOf(canvas: HTMLCanvasElement, show = (copy: () => void) => copy()): Promise<Blob | null> {
	return new Promise((done) => {
		const copy = () => {
			const [across, down] = [canvas.width, canvas.height];
			// The middle of it, as wide as a card is.
			const wide = Math.min(across, (down * 16) / 9);
			const high = (wide * 9) / 16;
			const picture = document.createElement('canvas');
			picture.width = Math.round(Math.min(COVER, wide));
			picture.height = Math.round((picture.width * 9) / 16);
			const middle = [(across - wide) / 2, (down - high) / 2, wide, high] as const;
			show(() => picture.getContext('2d')?.drawImage(canvas, ...middle, 0, 0, picture.width, picture.height));
			picture.toBlob(done, 'image/webp', 0.85);
		};
		// Asked from inside the engine's frame, it would run before the next is drawn.
		setTimeout(() => requestAnimationFrame(copy));
	});
}

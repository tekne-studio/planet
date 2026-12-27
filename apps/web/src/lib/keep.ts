/**
 * The files a page with no world keeps, by the name of their content, as a
 * world's server would: what a build opened there brings, what a person
 * gives, and the games this version ships, read from the page's own set. A
 * build brings every file it shows, a shipped game's among them, so it needs
 * nothing of the version that opens it.
 */
import { hashOf, kindOf } from './files';
import { Refused } from './instance';

const nameOf = (asset: string) => asset.replace('asset://', '');

export class Keep {
	readonly #files = new Map<string, Blob>();
	readonly #urls = new Map<string, string>();

	/** `serve` hears where each file is read, by its name, `<sha256>.<kind>`, once. */
	constructor(readonly serve: (name: string, url: string) => void) {}

	/** Knows a file the page can read where it is, with none of it read yet. */
	ships(asset: string, url: string): void {
		this.#at(nameOf(asset), url);
	}

	/** Keeps a file under its name. One known already stays as it is: a name is its content. */
	give(name: string, file: Blob): void {
		if (this.#urls.has(name)) return;
		this.#files.set(name, file);
		this.#at(name, URL.createObjectURL(file));
	}

	/** Names a file by its content and keeps it. Throws a `Refused` for a kind no world takes. */
	async upload(file: Blob): Promise<string> {
		const kind = kindOf(new Uint8Array(await file.slice(0, 16).arrayBuffer()));
		if (!kind) throw new Refused('kind');
		const name = `${await hashOf(file)}.${kind}`;
		this.give(name, file);
		return `asset://${name}`;
	}

	holds(asset: string): boolean {
		return this.#urls.has(nameOf(asset));
	}

	/** Reads a file. Throws a `Refused` for one it does not know or cannot reach. */
	async read(asset: string): Promise<Blob> {
		const name = nameOf(asset);
		const held = this.#files.get(name);
		if (held) return held;
		const url = this.#urls.get(name);
		const answer = url ? await fetch(url).catch(() => null) : null;
		if (!answer?.ok) throw new Refused('unreachable');
		const file = await answer.blob();
		this.#files.set(name, file);
		return file;
	}

	/** Lets every file go with the page. */
	free(): void {
		for (const url of this.#urls.values()) if (url.startsWith('blob:')) URL.revokeObjectURL(url);
	}

	#at(name: string, url: string) {
		this.#urls.set(name, url);
		this.serve(name, url);
	}
}

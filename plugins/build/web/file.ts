/**
 * A copy saved to a file: the engine writes its head, and the files its
 * parts show are read from the world and follow it, byte for byte, so the
 * file opens with no world alive. They are joined as blobs, never held by
 * the engine. Opened again, the engine reads the head, and each file inside
 * is held to its name before anything of it is sent to a world.
 */
import { hashOf } from '$lib/files';
import { Refused } from '$lib/instance';
import type { AloneSeam, Seam } from '$lib/plugins/plugin';
import { parseCopied, parseNeeds, parseRefused, parseWritten, type Copied, type Refusal } from './protocol';

/** The latest format of build the engine reads, as its crate says it (`crates/buildfile`): the one a space may have to be brought. */
export const FORMAT = 1;

/** The name a saved build is given: the day it was saved. */
export const nameOf = (day: Date): string => `build-${day.toISOString().slice(0, 10)}.build`;

/** Asks the engine for something, and waits on what `read` makes of its events. Throws a `Refused` with why it refused, or `otherwise` for a reason with no words here. */
function ask<Answer>(
	seam: AloneSeam,
	command: [kind: string, body?: Record<string, unknown>],
	read: (kind: string, event: Record<string, unknown>) => Answer | null,
	otherwise: Refusal
): Promise<Answer> {
	return new Promise((answered, failed) => {
		const stop = seam.listen((kind, event) => {
			const answer = read(kind, event);
			if (answer === null && kind !== 'refused') return;
			stop();
			if (answer !== null) answered(answer);
			else failed(new Refused(parseRefused(event) ?? otherwise));
		});
		seam.command(...command);
	});
}

/** A build in its pieces: the head the engine writes, and each file it shows by its name, in the order they follow it. */
export interface Pieces {
	head: Blob;
	files: ReadonlyMap<string, Blob>;
	/** The change it stood at when it was gathered, as `unsaved` says it; null of a copy. */
	at: number | null;
}

/** The pieces of what was copied, or of what was gathered, the `whole` of what is seen alone. Throws a `Refused`: `unreachable` when a file it shows could not be read. */
async function pieces(seam: AloneSeam, copied: Copied, whole: boolean): Promise<Pieces> {
	const files = await Promise.all(copied.files.map((name) => seam.read(`asset://${name}`)));
	const lengths = files.map((file) => file.size);
	const { head, at } = await ask(seam, ['write', { lengths, whole }], (kind, event) => (kind === 'written' ? parseWritten(event) : null), 'nothing');
	return { head: new Blob([head]), at, files: new Map(copied.files.map((name, at) => [name, files[at]!])) };
}

const joined = ({ head, files }: Pick<Pieces, 'head' | 'files'>) => new Blob([head, ...files.values()], { type: 'application/octet-stream' });

/** The whole file of what was copied. */
export const buildFile = async (seam: AloneSeam, copied: Copied): Promise<Blob> => joined(await pieces(seam, copied, false));

/** All that is seen alone, as it stands now, in its pieces. */
export async function alonePieces(seam: AloneSeam): Promise<Pieces> {
	const gathered = await ask(seam, ['gather'], (kind, event) => (kind === 'gathered' ? parseCopied(event) : null), 'nothing');
	return pieces(seam, gathered, true);
}

/** The whole file of all that is seen alone. */
export const aloneFile = async (seam: AloneSeam): Promise<Blob> => joined(await alonePieces(seam));

/** Shows what was read from a file alone, in place of all that was there. A body that walks it `stays` where it is. */
export async function seeAlone(seam: AloneSeam, stays = false): Promise<void> {
	await ask(seam, ['alone', { stays }], (kind) => (kind === 'stood' ? true : null), 'damaged');
}

/** The files a build brings along, each by its name, `<sha256>.<kind>`. */
export type Along = Map<string, Blob>;

/** The first bytes that say how many more it takes to read a build. */
const HEAD = 48;

/** Some first bytes as the seam carries them, base64. */
async function base64(bytes: Blob): Promise<string> {
	const held = new Uint8Array(await bytes.arrayBuffer());
	const parts: string[] = [];
	for (let at = 0; at < held.length; at += 0x8000) parts.push(String.fromCharCode(...held.subarray(at, at + 0x8000)));
	return btoa(parts.join(''));
}

/** Asks the engine to read a build off the first bytes of a file: what it holds, or how many bytes it takes. */
async function readHead(seam: AloneSeam, file: Blob, bytes: number): Promise<Copied | number> {
	const head = await base64(file.slice(0, bytes));
	const read = (kind: string, event: Record<string, unknown>) => (kind === 'copied' ? parseCopied(event) : kind === 'needs' ? parseNeeds(event) : null);
	return ask(seam, ['read', { head, length: file.size }], read, 'format');
}

/** Opens a build saved to a file: what it holds, and the files it brings. Throws a `Refused` with why it is none: `format`, `newer`, `damaged`, `size`, `nothing`. */
export async function openFile(seam: AloneSeam, file: Blob): Promise<{ copied: Copied; along: Along }> {
	let read = await readHead(seam, file, HEAD);
	if (typeof read === 'number') read = await readHead(seam, file, read);
	if (typeof read === 'number') throw new Refused('damaged');
	const along: Along = new Map();
	for (const [at, name] of read.files.entries()) {
		const [from, bytes] = read.inside[at] ?? [0, 0];
		const held = file.slice(from, from + bytes);
		if ((await hashOf(held)) !== name.split('.')[0]) throw new Refused('damaged');
		along.set(name, held);
	}
	return { copied: read, along };
}

/** Sends this world the files a build brings that it does not hold yet. Throws a `Refused` with the world's code. */
export async function send(seam: Seam, along: Along): Promise<void> {
	for (const [name, file] of along) {
		if (await seam.holds(`asset://${name}`)) continue;
		if ((await seam.upload(file)) !== `asset://${name}`) throw new Refused('kind');
	}
}

/** Gives a file to the person, the browser's download. */
export function download(file: Blob, name: string): void {
	const link = document.createElement('a');
	link.href = URL.createObjectURL(file);
	link.download = name;
	link.click();
	setTimeout(() => URL.revokeObjectURL(link.href), 0);
}

/**
 * A copy saved to a file: the engine writes its head, and the files its
 * parts show are read from the world and follow it, byte for byte, so the
 * file opens with no world alive. They are joined as blobs, never held by
 * the engine. Opened again, the engine reads the head, and each file inside
 * is held to its name before anything of it is sent to a world. The head
 * comes first, so a build still on its way is read before its files are here.
 */
import type { Source } from '$lib/arriving';
import { hashOf } from '$lib/files';
import { Refused } from '$lib/instance';
import type { AloneSeam, Headed, Seam } from '$lib/plugins/plugin';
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
	const { head, at } = await written(
		seam,
		files.map((file) => file.size),
		whole
	);
	return { head, at, files: new Map(copied.files.map((name, at) => [name, files[at]!])) };
}

/** The head of what was copied, which says how long each of its files is. */
async function written(seam: AloneSeam, lengths: number[], whole: boolean): Promise<{ head: Blob; at: number | null }> {
	const { head, at } = await ask(seam, ['write', { lengths, whole }], (kind, event) => (kind === 'written' ? parseWritten(event) : null), 'nothing');
	return { head: new Blob([head]), at };
}

/** What was copied, by its head alone: its files stay where they are. Throws a `Refused`: `unreachable` when the world does not say what one weighs. */
export async function buildHead(seam: Pick<Seam, 'command' | 'listen' | 'read' | 'length'>, copied: Copied): Promise<Headed> {
	const lengths = await Promise.all(copied.files.map((name) => seam.length(`asset://${name}`)));
	return { head: (await written(seam, lengths, false)).head, files: copied.files };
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

/** A file a build brings along: what it weighs, and its bytes once they are here and are what its name says. */
export interface Carried {
	bytes: number;
	/** Whether they are here, and reading them waits on nothing. */
	here(): boolean;
	/** What has the world take it from its host, unread here; none for one only this page has. */
	pass?: string;
	/** Throws a `Refused`: `damaged` when they are not what the name says, `unreachable` when they are not to come. */
	read(): Promise<Blob>;
}

/** The files a build brings along, each by its name, `<sha256>.<kind>`, in the order they come. */
export type Along = Map<string, Carried>;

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
async function readHead(seam: AloneSeam, file: Source, bytes: number): Promise<Copied | number> {
	const head = await base64(await file.read(0, bytes));
	const read = (kind: string, event: Record<string, unknown>) => (kind === 'copied' ? parseCopied(event) : kind === 'needs' ? parseNeeds(event) : null);
	return ask(seam, ['read', { head, length: file.size }], read, 'format');
}

/** Opens a build saved to a file, or on its way: what it holds, and the files it brings. Throws a `Refused` with why it is none: `format`, `newer`, `damaged`, `size`, `nothing`, or `unreachable` when its head is not to come. */
export async function openFile(seam: AloneSeam, file: Source): Promise<{ copied: Copied; along: Along }> {
	let read = await readHead(seam, file, HEAD);
	if (typeof read === 'number') read = await readHead(seam, file, read);
	if (typeof read === 'number') throw new Refused('damaged');
	const along: Along = new Map();
	for (const [at, name] of read.files.entries()) {
		const [from, bytes] = read.inside[at] ?? [0, 0];
		along.set(name, {
			bytes,
			here: () => file.has(from + bytes),
			pass: file.pass,
			async read() {
				const held = await file.read(from, from + bytes);
				if ((await hashOf(held)) !== name.split('.')[0]) throw new Refused('damaged');
				return held;
			}
		});
	}
	return { copied: read, along };
}

/** The files a build brings, once every one of them is here. Throws a `Refused`, as each does. */
export async function filesOf(along: Along): Promise<Map<string, Blob>> {
	const files = new Map<string, Blob>();
	for (const [name, file] of along) files.set(name, await file.read());
	return files;
}

/** Has this world hold a file a build brings, taken from its host where that has it, and else sent, unless it holds it already. Throws a `Refused`: `lost` when the build stopped coming before the file did, `damaged` when it is not what its name says, or the world's code. */
export async function sendOne(seam: Pick<Seam, 'holds' | 'bring' | 'upload'>, name: string, file: Carried): Promise<void> {
	if (file.pass && (await seam.bring(`asset://${name}`, file.pass))) return;
	if (await seam.holds(`asset://${name}`)) return;
	const bytes = await file.read().catch((error: unknown) => {
		throw error instanceof Refused && error.code === 'unreachable' ? new Refused('lost') : error;
	});
	if ((await seam.upload(bytes)) !== `asset://${name}`) throw new Refused('kind');
}

/** Gives a file to the person, the browser's download. */
export function download(file: Blob, name: string): void {
	const link = document.createElement('a');
	link.href = URL.createObjectURL(file);
	link.download = name;
	link.click();
	setTimeout(() => URL.revokeObjectURL(link.href), 0);
}

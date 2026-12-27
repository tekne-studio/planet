/**
 * A copy saved to a file: the engine writes its head, and the files its
 * parts show are read from the world and follow it, byte for byte, so the
 * file opens with no world alive. They are joined as blobs, never held by
 * the engine. Opened again, the engine reads the head, and each file inside
 * is held to its name before anything of it is sent to a world.
 */
import { Refused } from '$lib/instance';
import type { AloneSeam, Seam } from '$lib/plugins/plugin';
import { parseCopied, parseNeeds, parseRefused, parseWritten, type Copied } from './protocol';

/** The name a saved build is given: the day it was saved. */
export const nameOf = (day: Date): string => `build-${day.toISOString().slice(0, 10)}.build`;

/** The head the engine writes for what was copied, its files that long. Throws a `Refused` with why it wrote none. */
function headOf(seam: AloneSeam, lengths: number[]): Promise<Uint8Array<ArrayBuffer>> {
	return new Promise((written, failed) => {
		const stop = seam.listen((kind, event) => {
			const head = kind === 'written' ? parseWritten(event) : null;
			const refused = kind === 'refused' ? parseRefused(event) : null;
			if (!head && !refused) return;
			stop();
			if (head) written(head);
			else failed(new Refused(refused ?? 'nothing'));
		});
		seam.command('write', { lengths });
	});
}

/** The whole file of what was copied. Throws a `Refused`: `unreachable` when the world did not give a file it shows. */
export async function buildFile(seam: AloneSeam, copied: Copied): Promise<Blob> {
	const files = await Promise.all(copied.files.map((name) => seam.read(`asset://${name}`)));
	const head = await headOf(
		seam,
		files.map((file) => file.size)
	);
	return new Blob([head, ...files], { type: 'application/octet-stream' });
}

/** The files a build brings along, each by its name, `<sha256>.<kind>`. */
export type Along = Map<string, Blob>;

/** The first bytes that say how many more it takes to read a build. */
const HEAD = 48;

const hex = (bytes: ArrayBuffer): string => [...new Uint8Array(bytes)].map((byte) => byte.toString(16).padStart(2, '0')).join('');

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
	return new Promise((read, failed) => {
		const stop = seam.listen((kind, event) => {
			const answer = kind === 'copied' ? parseCopied(event) : kind === 'needs' ? parseNeeds(event) : null;
			const refused = kind === 'refused' ? parseRefused(event) : null;
			if (answer === null && !refused) return;
			stop();
			if (answer !== null) read(answer);
			else failed(new Refused(refused ?? 'format'));
		});
		seam.command('read', { head, length: file.size });
	});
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
		const hash = hex(await crypto.subtle.digest('SHA-256', await held.arrayBuffer()));
		if (hash !== name.split('.')[0]) throw new Refused('damaged');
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

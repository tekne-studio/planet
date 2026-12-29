/**
 * The page a space of one's own is brought from, when the world names one
 * (`spaces_view`), framed in the world's own dialog (`$lib/framed`). Its
 * build comes over in bytes, never as an address, so the world fetches
 * nothing it was told: they are read as a file from the disk is. A view that
 * hears this page reads `pieces` says the one chosen and how many bytes it
 * has, then a `piece` of them at a time, in order, and closes `done` after
 * the last or `lost` when no more is to come; any other hands it over whole.
 * One that hears it `asks` says the head alone, and a pass by which the world
 * has its host copy the files: this page asks for the bytes of one only where
 * that brings none.
 * Handed a build of this world's, the view keeps it as a new space instead: its
 * head alone where the view says it reads `heads`, since mundos finds the files
 * where the world keeps them, and asks this page only for one it does not.
 */
import { closeOf, saidBy } from '$lib/framed';
import type { Headed } from '$lib/plugins/plugin';

/** What the view says to the page. One whose token ran out names who it was for, by a mark this page only hands back; empty for none. */
export type FromSpaces =
	| { type: 'chosen'; name: string; file: Blob }
	| { type: 'chosen'; name: string; bytes: number }
	| { type: 'chosen'; name: string; bytes: number; head: Blob; pass: string }
	| { type: 'bytes'; from: number; bytes: ArrayBuffer | null }
	| { type: 'piece'; bytes: ArrayBuffer }
	| { type: 'want'; name: string }
	| { type: 'close'; reason: 'done' | 'file' | 'lost' }
	| { type: 'close'; reason: 'expired'; who: string };

/** What the page answers a view that is ready: what reads the person's spaces, the latest format of build read here, and what is to be kept, which `returns` with a person who enters again. Back from there, `began` is who was keeping it, for the view to ask before another account takes it. */
export const helloSpaces = (token: string, format: number, keep: Kept | null, began: string | null) =>
	({ v: 1, type: 'hello', token, format, keep, returns: true, began, pieces: true, asks: true }) as const;

/** Asks the view for bytes of the build chosen, one of its files whole. */
export const bytesWanted = (from: number, to: number) => ({ v: 1, type: 'want', from, to }) as const;

/** What a view is handed to keep: the build's head, or the whole of it for one that reads no head. */
export type Kept = ({ head: Blob } | { file: Blob }) & { cover: Blob | null };

/** Whether a view that is ready reads a build by its head, and asks for the files mundos lacks (`want`). */
export const readsHeads = (ready: unknown): boolean => saidBy(ready)?.heads === true;

/** The answer to a `want`: the file, null for one that could not be read. */
export const fileSaid = (name: string, file: Blob | null) => ({ v: 1, type: 'file', name, file }) as const;

/** The whole of a build, each of its files read from the world. */
export async function wholeOf({ head, files }: Headed, read: (name: string) => Promise<Blob>): Promise<Blob> {
	return new Blob([head, ...(await Promise.all(files.map(read)))], { type: 'application/octet-stream' });
}

/** Reads a message of the view's; null for anything else a window can say. */
export function readSpaces(data: unknown): FromSpaces | null {
	const said = saidBy(data);
	if (!said) return null;
	if (said.type === 'chosen' && typeof said.name === 'string' && said.file instanceof ArrayBuffer)
		return { type: 'chosen', name: said.name, file: new Blob([said.file]) };
	if (said.type === 'chosen' && typeof said.name === 'string' && Number.isSafeInteger(said.bytes) && (said.bytes as number) > 0) {
		const chosen = { type: 'chosen', name: said.name, bytes: said.bytes as number } as const;
		if (!(said.head instanceof ArrayBuffer)) return chosen;
		return { ...chosen, head: new Blob([said.head]), pass: typeof said.pass === 'string' ? said.pass : '' };
	}
	if (said.type === 'bytes' && typeof said.from === 'number') return { type: 'bytes', from: said.from, bytes: said.bytes instanceof ArrayBuffer ? said.bytes : null };
	if (said.type === 'piece' && said.bytes instanceof ArrayBuffer) return { type: 'piece', bytes: said.bytes };
	if (said.type === 'want' && typeof said.name === 'string') return { type: 'want', name: said.name };
	// `file` is not kept, for a file in its place; `lost` is one on its way that will not all come.
	if (said.type === 'close' && (said.reason === 'file' || said.reason === 'lost')) return { type: 'close', reason: said.reason };
	const close = closeOf(said);
	if (close?.reason !== 'expired') return close && { type: 'close', reason: 'done' };
	return { type: 'close', reason: 'expired', who: typeof said.who === 'string' ? said.who : '' };
}

/**
 * The page a space of one's own is brought from, when the world names one
 * (`spaces_view`), framed in the world's own dialog (`$lib/framed`). Its
 * build comes over in bytes, never as an address, so the world fetches
 * nothing it was told: they are read as a file from the disk is. A view that
 * hears this page reads `pieces` says the one chosen and how many bytes it
 * has, then a `piece` of them at a time, in order, and closes `done` after
 * the last or `lost` when no more is to come; any other hands it over whole.
 * Handed a build of this world's, the view keeps it as a new space instead.
 */
import { closeOf, saidBy } from '$lib/framed';
import type { Keeping } from '$lib/plugins/plugin';

/** What the view says to the page. One whose token ran out names who it was for, by a mark this page only hands back; empty for none. */
export type FromSpaces =
	| { type: 'chosen'; name: string; file: Blob }
	| { type: 'chosen'; name: string; bytes: number }
	| { type: 'piece'; bytes: ArrayBuffer }
	| { type: 'close'; reason: 'done' | 'file' | 'lost' }
	| { type: 'close'; reason: 'expired'; who: string };

/** What the page answers a view that is ready: what reads the person's spaces, the latest format of build read here, and what is to be kept, which `returns` with a person who enters again. Back from there, `began` is who was keeping it, for the view to ask before another account takes it. */
export const helloSpaces = (token: string, format: number, keep: Keeping | null, began: string | null) =>
	({ v: 1, type: 'hello', token, format, keep, returns: true, began, pieces: true }) as const;

/** Reads a message of the view's; null for anything else a window can say. */
export function readSpaces(data: unknown): FromSpaces | null {
	const said = saidBy(data);
	if (!said) return null;
	if (said.type === 'chosen' && typeof said.name === 'string' && said.file instanceof ArrayBuffer)
		return { type: 'chosen', name: said.name, file: new Blob([said.file]) };
	if (said.type === 'chosen' && typeof said.name === 'string' && Number.isSafeInteger(said.bytes) && (said.bytes as number) > 0)
		return { type: 'chosen', name: said.name, bytes: said.bytes as number };
	if (said.type === 'piece' && said.bytes instanceof ArrayBuffer) return { type: 'piece', bytes: said.bytes };
	// `file` is not kept, for a file in its place; `lost` is one on its way that will not all come.
	if (said.type === 'close' && (said.reason === 'file' || said.reason === 'lost')) return { type: 'close', reason: said.reason };
	const close = closeOf(said);
	if (close?.reason !== 'expired') return close && { type: 'close', reason: 'done' };
	return { type: 'close', reason: 'expired', who: typeof said.who === 'string' ? said.who : '' };
}

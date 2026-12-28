/**
 * The page a space of one's own is brought from, when the world names one
 * (`spaces_view`), framed in the world's own dialog (`$lib/framed`). Its
 * build comes over in bytes, never as an address, so the world fetches
 * nothing it was told: they are read as a file from the disk is. Handed a
 * build of this world's, the view keeps it as a new space instead.
 */
import { closeOf, saidBy, type Close } from '$lib/framed';
import type { Brought, Keeping } from '$lib/plugins/plugin';

/** What the view says to the page. */
export type FromSpaces = ({ type: 'chosen' } & Brought) | Close | { type: 'close'; reason: 'file' };

/** What the page answers a view that is ready: what reads the person's spaces, the latest format of build read here, and what is to be kept, which `returns` with a person who enters again. */
export const helloSpaces = (token: string, format: number, keep: Keeping | null) => ({ v: 1, type: 'hello', token, format, keep, returns: true }) as const;

/** Reads a message of the view's; null for anything else a window can say. */
export function readSpaces(data: unknown): FromSpaces | null {
	const said = saidBy(data);
	if (!said) return null;
	if (said.type === 'chosen' && typeof said.name === 'string' && said.file instanceof ArrayBuffer)
		return { type: 'chosen', name: said.name, file: new Blob([said.file]) };
	// Not kept, for a file in its place.
	if (said.type === 'close' && said.reason === 'file') return { type: 'close', reason: 'file' };
	return closeOf(said);
}

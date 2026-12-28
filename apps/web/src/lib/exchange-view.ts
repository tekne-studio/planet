/**
 * The page of mundos that asks which space leaves for one saved past its
 * account's limit, framed in a dialog of the page that saves it
 * (`$lib/framed`). It is told what mundos answered the save, and says what
 * the person chose: the save itself stays here.
 */
import { saidBy } from '$lib/framed';
import type { Choice } from '$lib/space';

/** Where it is, in the mundos a space is kept in. */
export const exchangeView = (mundos: string) => `${mundos}/spaces/frame/exchange`;

/** What the page answers a view that is ready: the space's own pass, and what the save was answered. */
export const helloExchange = (token: string, full: object) => ({ v: 1, type: 'hello', token, full }) as const;

/** What the person chose; null for anything else a window can say. */
export function readExchange(data: unknown): Choice | null {
	const said = saidBy(data);
	if (said?.type === 'close') return said.reason === 'file' ? 'file' : 'back';
	// Both go into an address: an id and a piece's name, and nothing else.
	const plain = (value: unknown): value is string => typeof value === 'string' && /^[a-z0-9.]+$/.test(value);
	if (said?.type !== 'chosen' || !plain(said.id) || !plain(said.seen)) return null;
	return { id: said.id, seen: said.seen };
}

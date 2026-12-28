/**
 * The page an avatar is chosen or made in, when the world names one
 * (`avatar_view`), framed in the world's own dialog (`$lib/framed`).
 */
import { closeOf, saidBy, type Close } from '$lib/framed';

/** An avatar chosen: its asset reference, and the proof a URL is worn by (`Wear.proof` on the wire). */
export interface Chosen {
	/** Empty for the world's own. */
	avatar: string;
	/** Empty for one that needs none: the version's, or the account's own. */
	proof: string;
}

/** What the view says to the page. */
export type FromView = ({ type: 'chosen' } & Chosen) | Close;

/** What the page answers a view that is ready. */
export interface Hello {
	v: 1;
	type: 'hello';
	/** What the view may do in the person's name; null for a visitor. */
	token: string | null;
	/** The asset reference worn. */
	current: string;
}

export const hello = (token: string | null, current: string): Hello => ({ v: 1, type: 'hello', token, current });

/** Reads a message of the view's; null for anything else a window can say. */
export function readView(data: unknown): FromView | null {
	const said = saidBy(data);
	if (!said) return null;
	if (said.type === 'chosen' && typeof said.avatar === 'string' && typeof said.proof === 'string')
		return { type: 'chosen', avatar: said.avatar, proof: said.proof };
	return closeOf(said);
}

/**
 * The page an avatar is chosen or made in, when the world names one
 * (`avatar_view`): another origin's, framed in the world's own dialog. The
 * two speak four messages, `{ v: 1, type, ... }`, and an unknown one says
 * nothing. What arrives counts only from the frame itself and from the
 * view's origin, and what is sent goes to that origin alone. The dialog is
 * the ground of both: told the theme, a view that paints none of its own
 * stands on it as one surface.
 */

/** An avatar chosen: its asset reference, and the proof a URL is worn by (`Wear.proof` on the wire). */
export interface Chosen {
	/** Empty for the world's own. */
	avatar: string;
	/** Empty for one that needs none: the version's, or the account's own. */
	proof: string;
}

/** What the view says to the page. */
export type FromView = { type: 'ready' } | ({ type: 'chosen' } & Chosen) | { type: 'close'; reason: 'done' | 'expired' };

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

/** The address the frame opens, or null when the world names no view a page can frame. */
export function viewAddress(view: string, host: string, lang: string, theme: 'light' | 'dark'): URL | null {
	if (!URL.canParse(view)) return null;
	const address = new URL(view);
	if (address.protocol !== 'https:' && address.protocol !== 'http:') return null;
	address.searchParams.set('host', host);
	address.searchParams.set('lang', lang);
	address.searchParams.set('theme', theme);
	return address;
}

/** Reads a message of the view's; null for anything else a window can say. */
export function readView(data: unknown): FromView | null {
	if (typeof data !== 'object' || data === null) return null;
	const said = data as Record<string, unknown>;
	if (said.v !== 1) return null;
	if (said.type === 'ready') return { type: 'ready' };
	if (said.type === 'chosen' && typeof said.avatar === 'string' && typeof said.proof === 'string')
		return { type: 'chosen', avatar: said.avatar, proof: said.proof };
	if (said.type === 'close' && (said.reason === 'done' || said.reason === 'expired')) return { type: 'close', reason: said.reason };
	return null;
}

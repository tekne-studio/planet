/**
 * A page of another origin framed in a dialog of the world's
 * (`$lib/engine/Framed.svelte`): one an avatar is chosen in, one a space is
 * brought from. The two speak in messages, `{ v: 1, type, ... }`, and an
 * unknown one says nothing: the view is `ready`, this page says `hello`, the
 * view says how much of the window it `fits`, what was `chosen`, and asks to
 * `close`. What arrives counts only
 * from the frame itself and from the view's origin, and what is sent goes to
 * that origin alone. The dialog is the ground of both: told the theme, a view
 * that paints none of its own stands on it as one surface.
 */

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

/** The view asks to be closed: it is done, or its token ran out. */
export type Close = { type: 'close'; reason: 'done' | 'expired' };

/** How much a view needs to say what it says: its height, and whether it takes a page's width or a small box's. */
export type Fit = { height: number; wide: boolean };

/** What a view takes while it is on its way: a line, in a small box. */
export const WAITS: Fit = { height: 64, wide: false };

/** What a message of this version says; null for anything else a window can say. */
export function saidBy(data: unknown): Record<string, unknown> | null {
	if (typeof data !== 'object' || data === null) return null;
	const said = data as Record<string, unknown>;
	return said.v === 1 && typeof said.type === 'string' ? said : null;
}

/** A message that says how much the view needs; null for any other. */
export function fitOf(said: Record<string, unknown>): Fit | null {
	const { type, height, wide } = said;
	if (type !== 'fits' || typeof wide !== 'boolean') return null;
	return typeof height === 'number' && Number.isFinite(height) && height > 0 ? { height, wide } : null;
}

/** A message that asks to close; null for any other. */
export function closeOf(said: Record<string, unknown>): Close | null {
	if (said.type !== 'close' || (said.reason !== 'done' && said.reason !== 'expired')) return null;
	return { type: 'close', reason: said.reason };
}

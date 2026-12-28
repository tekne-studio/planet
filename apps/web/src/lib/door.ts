/**
 * mundos's door. Every load passes through it: a page that
 * arrives with no word from the door goes there, and comes back with a token
 * mundos signed, or as a guest, in the address's fragment, which browsers
 * keep out of requests and logs. Asked for them, the door adds a token for
 * each view this page frames: `&view=…` for the one avatars are chosen in,
 * `&spaces=…` for the one a space is brought from. This page hands each to
 * its frame and to nobody else. The language the person reads in mundos
 * comes back beside it, in the query: `/?lang=pt#identity=…`.
 */

const WORD = /^#identity=([^&]+)(?:&view=([^&]+))?(?:&spaces=([^&]+))?$/;
/** Where the address waits while the page is at the door, which sends everyone back to `/`. */
const KEPT = 'planet.address';

/** What the door said, and the address the page had before it went there. */
export interface Arrival {
	/** A token mundos signed, or `guest`. */
	identity: string;
	/** What the person may do in the avatar view. Null for a visitor, and when none was asked for. */
	view: string | null;
	/** What brings the person's spaces here. Null when none was asked for, and for one who may bring none. */
	spaces: string | null;
	/** Where to go back to: the query and the place the page left with. */
	address: string;
}

/** What the door left in the address, or null for a page yet to pass through it. */
export function arrival(): Arrival | null {
	const word = WORD.exec(location.hash);
	if (!word) return null;
	let before = '';
	try {
		before = sessionStorage.getItem(KEPT) ?? '';
		sessionStorage.removeItem(KEPT);
	} catch {
		// storage blocked: the page comes back to the world's own address
	}
	const token = (said: string | undefined) => (said ? decodeURIComponent(said) : null);
	return { identity: decodeURIComponent(word[1]), view: token(word[2]), spaces: token(word[3]), address: `/${before}` };
}

/** The cookie that keeps the language the door said last. */
const SAID = 'lang_door';

/**
 * The language mundos says the person reads, on the way back from the door,
 * when it is a new one: a code mundos and this page share. Said again as it
 * was, it is null, and a language picked here since stands; picked anew in
 * mundos, it wins. It rides the query, where a world that does not read it
 * loses nothing, and needs no signature: it is a preference, never who
 * someone is.
 */
export function newLanguage(): string | null {
	const said = new URLSearchParams(location.search).get('lang');
	if (!said) return null;
	const before = new RegExp(`(?:^|; )${SAID}=([^;]+)`).exec(document.cookie)?.[1];
	document.cookie = `${SAID}=${encodeURIComponent(said)}; path=/; max-age=${60 * 60 * 24 * 365}; samesite=lax`;
	return said === before ? null : said;
}

/**
 * Goes to the door, keeping the address for the way back: a place in a link
 * survives the sign in. `asks` names the views whose tokens come back too: only
 * a page that reads one asks for it, since one that does not would take it for
 * part of the identity. The page is left here.
 */
export function pass(door: string, asks: { view: boolean; spaces: boolean }): void {
	try {
		sessionStorage.setItem(KEPT, location.search + location.hash);
	} catch {
		// storage blocked: the entry goes on, from the world's own address
	}
	location.replace(`${door}?host=${encodeURIComponent(location.host)}${asks.view ? '&view=1' : ''}${asks.spaces ? '&spaces=1' : ''}`);
}

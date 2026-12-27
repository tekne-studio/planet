/**
 * The page that shows a file alone, with no world, and how a world's page
 * hands it one: by the address of a blob, which only this origin reads and
 * which goes with the page that made it, so nothing is sent anywhere.
 */

/** Where the page is served. */
export const ALONE = '/alone';

/** How long a file handed over is kept for the page that opens to read it. */
const KEPT_MS = 60_000;

/**
 * Opens the page and hands it the file once `making` resolves. Called in the
 * click itself: a browser lets a click open a page, and nothing later.
 * Throws what `making` throws, with the page closed again.
 */
export async function openAlone(making: () => Promise<Blob>): Promise<void> {
	const page = window.open('about:blank');
	try {
		const url = URL.createObjectURL(await making());
		setTimeout(() => URL.revokeObjectURL(url), KEPT_MS);
		if (page) page.location.href = `${ALONE}#${url}`;
	} catch (error) {
		page?.close();
		throw error;
	}
}

/** The blob an address hands over, null when it hands none: one of this origin's own, and never another address. */
export function handed(hash: string, origin: string): string | null {
	const url = hash.replace(/^#/, '');
	return url.startsWith(`blob:${origin}/`) ? url : null;
}

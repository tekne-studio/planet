/**
 * A build on its way to the person's spaces, set aside while they enter again.
 * The page goes through mundos's door and comes back a new one, so the build
 * waits in this browser, under a name only this tab knows: another tab, or
 * another person at this browser, is never handed it.
 */
import type { Keeping } from '$lib/plugins/plugin';

/** What waits: the build, the format it is written in, and who was keeping it, as the view named them; empty when it did not. */
export type Aside = Keeping & { format: number; who: string };

/** Where builds wait, each under its name. */
export interface Shelf {
	put(name: string, aside: Aside, at: number): Promise<void>;
	/** Takes one away with it, and every one put there before `since`. */
	take(name: string, since: number): Promise<Aside | null>;
}

/** The tab's own memory, which goes through the door with it. */
type Tab = Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>;

const NAME = 'planet.aside';
/** How long one waits: what was left behind by a tab that never came back is let go. */
const WAITS_MS = 24 * 60 * 60 * 1000;

/** Sets a build aside, and answers whether it waits. */
export async function setAside(aside: Aside, tab: () => Tab = () => sessionStorage, on: Shelf = shelf): Promise<boolean> {
	const name = crypto.randomUUID();
	try {
		await on.put(name, aside, Date.now());
		tab().setItem(NAME, name);
		return true;
	} catch {
		// storage blocked or full: nothing waits
		return false;
	}
}

/** Takes back what this tab set aside, once; null for nothing. */
export async function takeAside(tab: () => Tab = () => sessionStorage, on: Shelf = shelf): Promise<Aside | null> {
	try {
		const name = tab().getItem(NAME);
		if (!name) return null;
		const aside = await on.take(name, Date.now() - WAITS_MS);
		tab().removeItem(NAME);
		// One that an earlier version of this page set aside is not read.
		return aside?.head ? aside : null;
	} catch {
		return null;
	}
}

const STORE = 'builds';

function opened(): Promise<IDBDatabase> {
	return new Promise((done, fail) => {
		const asked = indexedDB.open(NAME, 1);
		asked.onupgradeneeded = () => asked.result.createObjectStore(STORE);
		asked.onsuccess = () => done(asked.result);
		asked.onerror = () => fail(asked.error);
	});
}

/** Runs what `work` asks of the store, whole or not at all, and answers what it left in `said`. */
async function within<T>(work: (store: IDBObjectStore, say: (said: T) => void) => void): Promise<T | undefined> {
	const db = await opened();
	try {
		return await new Promise((done, fail) => {
			let said: T | undefined;
			const under = db.transaction(STORE, 'readwrite');
			work(under.objectStore(STORE), (now) => (said = now));
			under.oncomplete = () => done(said);
			under.onabort = () => fail(under.error);
		});
	} finally {
		db.close();
	}
}

/** The browser's own store: a build is a file, too large for the tab's memory. */
const shelf: Shelf = {
	async put(name, aside, at) {
		await within((store) => store.put({ ...aside, at }, name));
	},
	async take(name, since) {
		const held = await within<Aside>((store, say) => {
			store.openCursor().onsuccess = ({ target }) => {
				const cursor = (target as IDBRequest<IDBCursorWithValue | null>).result;
				if (!cursor) return;
				const { at, ...aside } = cursor.value as Aside & { at: number };
				if (cursor.key === name) say(aside);
				if (cursor.key === name || at < since) cursor.delete();
				cursor.continue();
			};
		});
		return held ?? null;
	}
};

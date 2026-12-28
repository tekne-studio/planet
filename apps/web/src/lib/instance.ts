/**
 * The world's own routes, as a page asks them (`server/internal/api`). One
 * origin holds the page, the routes and the socket, so every address here is
 * a path.
 */
import type { Level } from '$lib/engine/protocol';
import type { Recipe } from '$lib/world';

/** What a world says it is. */
export interface About {
	/** The world's name in mundos. Empty for a world that runs alone. */
	name: string;
	founded: boolean;
	/** Null while the world is unfounded. */
	recipe: Recipe | null;
	protocol: number;
	version: string;
	/** The plugins that are on, each with the version of its seam. */
	plugins: { name: string; version: number }[];
	/** mundos's door, which every load passes through. Empty for a world that runs alone. */
	door: string;
	/** The page an avatar is chosen in, to frame ($lib/avatar-view). Empty when the world names none. */
	avatar_view: string;
	/** The page a space of one's own is brought from, to frame ($lib/spaces-view). Empty when the world names none. */
	spaces_view: string;
	/** Where the world's files are read from: `asset://x` is `<files>/x` ($lib/files). */
	files: string;
}

/** Who the server takes this page's visitor for. */
export interface Entered {
	level: Level;
	/** The account's name, as mundos signed it. Empty for a visitor. */
	name: string;
	/** The account's avatar, as mundos signed it: the VRM's URL. Empty when it has none, and for a visitor. */
	avatar: string;
	/** Shown on the socket and on a founding. Empty for a visitor, who enters as a guest. */
	key: string;
}

/** The world's socket and its files, as the page hands them to the engine. */
export interface Link {
	/** The socket's address, the key in it. */
	url: string;
	/** Where the world's files are read from: what `asset://` stands for. */
	files: string;
	/**
	 * Asked before the link is opened again after a drop. The page checks its
	 * key here, and goes through the door for a new one when the old expired.
	 */
	again?: () => Promise<void>;
}

/** A route's refusal: the server's code, or `unreachable` for a server that stayed silent. */
export class Refused extends Error {
	constructor(readonly code: string) {
		super(code);
	}
}

async function ask<T>(path: string, init?: RequestInit): Promise<T> {
	let response: Response;
	try {
		response = await fetch(path, init);
	} catch {
		throw new Refused('unreachable');
	}
	const body: unknown = await response.json().catch(() => null);
	if (!response.ok) {
		const code = (body as { error?: unknown } | null)?.error;
		throw new Refused(typeof code === 'string' ? code : 'unreachable');
	}
	return body as T;
}

const bearer = (key: string): Record<string, string> => (key ? { authorization: `Bearer ${key}` } : {});

export const about = () => ask<About>('/api/world');

/** Trades what the door gave the page, a token or `guest`, for who the page is here. */
export const enter = (identity: string) =>
	ask<Entered>('/api/enter', { method: 'POST', body: JSON.stringify({ identity }) });

/** Freezes the recipe of an unfounded world. An admin's alone. */
export const found = (recipe: Recipe, key: string) =>
	ask<About>('/api/world', { method: 'POST', headers: bearer(key), body: JSON.stringify(recipe) });

/** Turns one of the version's plugins on or off for this world. An admin's alone. */
export const switchPlugin = (name: string, on: boolean, key: string) =>
	ask<About>('/api/plugins', { method: 'POST', headers: bearer(key), body: JSON.stringify({ name, on }) });

/** Whether a key still stands. Only the server's own word ends a key: silence keeps it. */
export async function stands(key: string): Promise<boolean> {
	try {
		return (await fetch('/api/me', { headers: bearer(key) })).status !== 401;
	} catch {
		return true;
	}
}

/** The world socket's address, for this key. The bare address is a visitor's. */
export function socket(key: string): string {
	const url = new URL('/api/socket', location.href);
	url.protocol = url.protocol.replace('http', 'ws');
	if (key) url.searchParams.set('key', key);
	return url.href;
}

/** Whether a level builds: a builder's and an admin's. With no world to say a level, nothing is built. */
export const builds = (level: Level | null) => level === 'builder' || level === 'admin';

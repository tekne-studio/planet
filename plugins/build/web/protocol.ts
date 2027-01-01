/**
 * Building's own part of the seam: the commands `build.take`, `build.paint`,
 * `build.finish`, `build.edge`, `build.platform`, `build.lay`, `build.stairs`, `build.climb`, `build.open`, `build.raze`, `build.outline`,
 * `build.undo`, `build.redo`, `build.reach`, `build.copy`, `build.write`, `build.read`,
 * `build.bring`, `build.turn`, `build.shift`, `build.meet`, `build.hold`,
 * `build.stand`, `build.adjust`, `build.keep`, `build.arrived`, `build.drop` and `build.state`, and the events `build.hand`, `build.over`, `build.stroke`,
 * `build.refused`, `build.history`, `build.copied`, `build.written`,
 * `build.needs`, `build.brought`, `build.stood`, `build.trying`, `build.waits`, `build.within` and `build.razed`, as the plugin's crate
 * writes them. Pure: no WASM, no DOM.
 */

/** What a hand does while building: three make a stroke, one drag each, the fourth lays a platform, the fifth stands stairs ahead of the body, and the sixth works with what stands whole: a volume, a copy, a build from a file. */
export type Tool = 'create' | 'delete' | 'paint' | 'platform' | 'stairs' | 'volume';
export const tools = ['create', 'delete', 'paint', 'platform', 'stairs', 'volume'] as const satisfies readonly Tool[];

/** How what is laid takes the light: lit, see-through, or shining and lighting what is near. */
export type Finish = 'matte' | 'glass' | 'light';
export const finishes = ['matte', 'glass', 'light'] as const satisfies readonly Finish[];

/** The line drawn around each side of what is laid. */
export type Edge = 'none' | 'black' | 'white';
export const edges = ['none', 'black', 'white'] as const satisfies readonly Edge[];

/** The sides a platform can have, in cells. The engine takes the nearest. */
export const platforms = [8, 16, 32, 64] as const;

/** What carries a platform down to the ground: a deck's pillars under an open slab, every column filled, or nothing, a slab that floats. */
export type Base = 'deck' | 'solid' | 'floating';
export const bases = ['deck', 'solid', 'floating'] as const satisfies readonly Base[];

/** Which way a flight of stairs goes: down from an edge ahead or else up, or one of them alone. */
export type Way = 'auto' | 'up' | 'down';
export const ways = ['auto', 'up', 'down'] as const satisfies readonly Way[];

/** How the next flight of stairs is made: its width and the depth of each step in cells, and how many steps, null for as many as reach. Each step is a cell high. */
export interface Stairs {
	way: Way;
	width: number;
	depth: number;
	steps: number | null;
}
/** What a flight can be asked for. The engine takes the nearest. */
export const stairWidths = [2, 4, 8, 16] as const;
export const stairDepths = [1, 2, 3] as const;
export const stairSteps = [4, 8, 16, 32] as const;

/** How far around the body a copy or a delete takes, in cells of half a metre. The engine takes the nearest. */
export const reaches = [32, 64, 128, 256] as const;

/** How a build brought meets the ground: on it with none of it under, as high as it stood, or as high with its columns taken down to the ground. */
export type Footing = 'as_is' | 'as_it_stood' | 'pillars';
export const footings = ['as_is', 'as_it_stood', 'pillars'] as const satisfies readonly Footing[];

/** Why what was asked for was not done: where the body stands, who it is, what is there, or what a file holds. */
const refusals = ['sea', 'seam', 'high', 'large', 'low', 'level', 'empty', 'nothing', 'steps', 'far', 'size', 'much', 'busy', 'format', 'newer', 'damaged', 'world'] as const;
export type Refusal = (typeof refusals)[number];

/** `build.hand`: the tool in hand, null when not building, the colour it lays, in which finish and with which edge, the side of the next platform, and how the next stairs are made. */
export interface Hand {
	tool: Tool | null;
	/** Index into the world's palette. */
	paint: number;
	finish: Finish;
	edge: Edge;
	platform: number;
	stairs: Stairs;
}

/** `build.history`: whether there is a change to take back, and one to put back. */
export interface History {
	undo: boolean;
	redo: boolean;
}

/** `build.copied`: what was copied, as it is laid again: its landmarks and its portals stay where they are. */
export interface Copied {
	cells: number;
	parts: number;
	/** Whether something built goes on past the reach, and is cut there. */
	cut: boolean;
	/** The files its parts show, `<sha256>.<kind>`, in the order they go in the file. */
	files: string[];
	/** Where each is in the file it was read from, its first byte and how many: none for a copy of what stands here. */
	inside: [number, number][];
}

/** What is under way with a copy or a build, for its button to wait on: a copy made, one saved, a file opened, a space chosen, a build stood, what stands around deleted. */
export type Busy = 'copy' | 'save' | 'open' | 'space' | 'keep' | 'stand' | 'raze' | null;

/** `build.brought`: a build in hand to be stood, seen where it would stand. */
export interface Brought {
	/** Quarters it is turned. */
	quarters: number;
	/** How far it was moved from the body, in cells: along the sector's two ways, and up. */
	by: [number, number, number];
	footing: Footing;
	/** Whether it says the ground it stood on, to stand as high over the ground here. */
	stood: boolean;
	/** Whether a column of it stood on the ground, to be taken down to it. */
	pillars: boolean;
	/** Whether it stays where it is as the body goes. */
	held: boolean;
	/** Whether its place is worked out, and it would stand there. */
	ready: boolean;
	/** Why it cannot stand there. */
	refusal: Refusal | null;
}

const isTool = (value: unknown): value is Tool => tools.some((tool) => tool === value);

/** Reads a `hand` event. Null for one that is not a hand. */
export function parseHand(event: Record<string, unknown>): Hand | null {
	const { tool, paint, platform } = event;
	if (tool !== null && !isTool(tool)) return null;
	if (typeof paint !== 'number' || typeof platform !== 'number') return null;
	const finish = finishes.find((finish) => finish === event.finish);
	const edge = edges.find((edge) => edge === event.edge);
	const stairs = parseStairs(event.stairs);
	if (!finish || !edge || !stairs) return null;
	return { tool, paint, finish, edge, platform, stairs };
}

function parseStairs(value: unknown): Stairs | null {
	const { width, depth, steps, way: said } = (value ?? {}) as Record<string, unknown>;
	const way = ways.find((way) => way === said);
	if (!way || typeof width !== 'number' || typeof depth !== 'number') return null;
	if (steps !== null && typeof steps !== 'number') return null;
	return { way, width, depth, steps };
}

/** Reads an `over` event: whether a volume stands under the body. Null for one that does not say. */
export function parseOver(event: Record<string, unknown>): boolean | null {
	return typeof event.volume === 'boolean' ? event.volume : null;
}

/** Reads a `stroke` event: how many cells the stroke being drawn covers across, along and up. Null when none is drawn. */
export function parseStroke(event: Record<string, unknown>): [number, number, number] | null {
	const { size } = event;
	if (!Array.isArray(size) || size.length !== 3 || !size.every((cells) => typeof cells === 'number')) return null;
	return [size[0], size[1], size[2]];
}

/** Reads a `refused` event. Null for a reason this front end has no words for. */
export function parseRefused(event: Record<string, unknown>): Refusal | null {
	return refusals.find((reason) => reason === event.reason) ?? null;
}

/** `build.trying`: a build that landed and is not kept yet, and whether it may be taken back in hand: not once something else was changed after it. */
export interface Tried {
	adjusts: boolean;
}

/** Reads a `trying` event: the build being tried, null for none. */
export function parseTrying(event: Record<string, unknown>): Tried | null {
	const { adjusts } = (event.now ?? {}) as Record<string, unknown>;
	return typeof adjusts === 'boolean' ? { adjusts } : null;
}

/** Reads a `waits` event: the files the builds kept still wait for, once one was undone. Null for one that does not say. */
export function parseWaits(event: Record<string, unknown>): ReadonlySet<string> | null {
	const { files } = event;
	return Array.isArray(files) && files.every((name) => typeof name === 'string') ? new Set<string>(files) : null;
}

/** Reads a `history` event. Null for one that is not a history. */
export function parseHistory(event: Record<string, unknown>): History | null {
	const { undo, redo } = event;
	if (typeof undo !== 'boolean' || typeof redo !== 'boolean') return null;
	return { undo, redo };
}

/** A cut set across a build seen alone: how high it is and may be, in blocks over the floor, and what would leave. */
export interface Cuts {
	height: number;
	most: number;
	cells: number;
	parts: number;
}

/** Reads a `cuts` event: the cut now set, null for none. */
export function parseCuts(event: Record<string, unknown>): Cuts | null {
	const { height, most, cells, parts } = (event.now ?? {}) as Record<string, unknown>;
	if (typeof height !== 'number' || typeof most !== 'number' || typeof cells !== 'number' || typeof parts !== 'number') return null;
	return { height, most, cells, parts };
}

/** `build.within`: what stands within the reach shown. */
export interface Within {
	/** Null while they are being counted. */
	cells: number | null;
	/** The items that are no landmark and no portal. */
	parts: number;
	landmarks: number;
	portals: number;
	/** Volumes with nothing in them. */
	empty: number;
}

/** Reads a `within` event: what stands within the reach shown, null with none shown. */
export function parseWithin(event: Record<string, unknown>): Within | null {
	const { cells, parts, landmarks, portals, empty } = (event.now ?? {}) as Record<string, unknown>;
	if (cells !== null && typeof cells !== 'number') return null;
	if (typeof parts !== 'number' || typeof landmarks !== 'number' || typeof portals !== 'number' || typeof empty !== 'number') return null;
	return { cells, parts, landmarks, portals, empty };
}

/** Reads a `copied` event. Null for one that does not say what was copied. */
export function parseCopied(event: Record<string, unknown>): Copied | null {
	const { cells, parts, cut, files } = event;
	if (typeof cells !== 'number' || typeof parts !== 'number' || typeof cut !== 'boolean') return null;
	if (!Array.isArray(files) || !files.every((name) => typeof name === 'string')) return null;
	const inside = event.inside ?? [];
	if (!Array.isArray(inside) || !inside.every(isRange)) return null;
	return { cells, parts, cut, files, inside };
}

const isRange = (value: unknown): value is [number, number] =>
	Array.isArray(value) && value.length === 2 && value.every((n) => typeof n === 'number');

/** Reads a `needs` event: how many of a file's first bytes it takes to read it. Null for one that does not say. */
export function parseNeeds(event: Record<string, unknown>): number | null {
	return typeof event.bytes === 'number' ? event.bytes : null;
}

/** Reads a `brought` event: the build in hand, null once it is down or for one that is none. */
export function parseBrought(event: Record<string, unknown>): Brought | null {
	const now = event.now as Record<string, unknown> | null | undefined;
	if (!now) return null;
	const { quarters, by, stood, pillars, held, ready } = now;
	const footing = footings.find((footing) => footing === now.footing);
	if (typeof quarters !== 'number' || typeof stood !== 'boolean' || typeof pillars !== 'boolean' || typeof held !== 'boolean' || typeof ready !== 'boolean' || !footing) return null;
	if (!Array.isArray(by) || by.length !== 3 || !by.every((n) => typeof n === 'number')) return null;
	return { quarters, by: [by[0], by[1], by[2]], footing, stood, pillars, held, ready, refusal: parseRefused({ reason: now.refusal }) };
}

/** Reads a `written` event: the first bytes of the file of what was copied, and the change what is seen alone stood at. Null for one that holds none. */
export function parseWritten(event: Record<string, unknown>): { head: Uint8Array<ArrayBuffer>; at: number | null } | null {
	if (typeof event.head !== 'string') return null;
	const head = Uint8Array.from(atob(event.head), (byte) => byte.charCodeAt(0));
	return { head, at: typeof event.at === 'number' ? event.at : null };
}

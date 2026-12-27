/**
 * Building's own part of the seam: the commands `build.take`, `build.paint`,
 * `build.finish`, `build.edge`, `build.platform`, `build.lay`, `build.open`, `build.close`,
 * `build.undo`, `build.redo`, `build.reach`, `build.copy`, `build.write` and
 * `build.state`, and the events `build.hand`, `build.over`, `build.stroke`,
 * `build.refused`, `build.history`, `build.copied` and `build.written`, as the
 * plugin's crate writes them. Pure: no WASM, no DOM.
 */

/** What a hand does while building: three make a stroke, one drag each, and the fourth works with the volume where the body stands. */
export type Tool = 'create' | 'delete' | 'paint' | 'volume';
export const tools = ['create', 'delete', 'paint', 'volume'] as const satisfies readonly Tool[];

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

/** How far around the body a copy takes, in cells of half a metre. The engine takes the nearest. */
export const reaches = [32, 64, 128, 256] as const;

/** Why a tool was not handed over, no platform laid, no volume deleted or nothing copied: where the body stands, who it is, or what is there. */
export type Refusal = 'sea' | 'seam' | 'high' | 'level' | 'empty' | 'nothing' | 'far' | 'size';
const refusals = ['sea', 'seam', 'high', 'level', 'empty', 'nothing', 'far', 'size'] as const satisfies readonly Refusal[];

/** `build.hand`: the tool in hand, null when not building, the colour it lays, in which finish and with which edge, and the side of the next platform. */
export interface Hand {
	tool: Tool | null;
	/** Index into the world's palette. */
	paint: number;
	finish: Finish;
	edge: Edge;
	platform: number;
}

/** `build.history`: whether there is a change to take back, and one to put back. */
export interface History {
	undo: boolean;
	redo: boolean;
}

/** `build.copied`: what was copied, and what of it does not come. */
export interface Copied {
	cells: number;
	parts: number;
	/** Portals that lead to a landmark that stays behind, and so lead nowhere in the copy. */
	astray: number;
	/** Whether something built goes on past the reach, and is cut there. */
	cut: boolean;
	/** The files its parts show, `<sha256>.<kind>`, in the order they go in the file. */
	files: string[];
}

const isTool = (value: unknown): value is Tool => tools.some((tool) => tool === value);

/** Reads a `hand` event. Null for one that is not a hand. */
export function parseHand(event: Record<string, unknown>): Hand | null {
	const { tool, paint, platform } = event;
	if (tool !== null && !isTool(tool)) return null;
	if (typeof paint !== 'number' || typeof platform !== 'number') return null;
	const finish = finishes.find((finish) => finish === event.finish);
	const edge = edges.find((edge) => edge === event.edge);
	if (!finish || !edge) return null;
	return { tool, paint, finish, edge, platform };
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

/** Reads a `history` event. Null for one that is not a history. */
export function parseHistory(event: Record<string, unknown>): History | null {
	const { undo, redo } = event;
	if (typeof undo !== 'boolean' || typeof redo !== 'boolean') return null;
	return { undo, redo };
}

/** Reads a `copied` event. Null for one that does not say what was copied. */
export function parseCopied(event: Record<string, unknown>): Copied | null {
	const { cells, parts, astray, cut, files } = event;
	if (typeof cells !== 'number' || typeof parts !== 'number' || typeof astray !== 'number' || typeof cut !== 'boolean') return null;
	if (!Array.isArray(files) || !files.every((name) => typeof name === 'string')) return null;
	return { cells, parts, astray, cut, files };
}

/** Reads a `written` event: the first bytes of the file of what was copied. Null for one that holds none. */
export function parseWritten(event: Record<string, unknown>): Uint8Array<ArrayBuffer> | null {
	if (typeof event.head !== 'string') return null;
	return Uint8Array.from(atob(event.head), (byte) => byte.charCodeAt(0));
}

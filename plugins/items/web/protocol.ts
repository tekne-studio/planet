/**
 * Items' own part of the seam: the commands `items.edit`, `items.take`,
 * `items.pick`, `items.mode`, `items.set`, `items.duplicate`,
 * `items.remove`, `items.paint`, `items.finish`, `items.edge`,
 * `items.state`, `items.list`,
 * `items.chart`, `items.favour` and `items.home`, and the events
 * `items.hand`, `items.picked`,
 * `items.refused`, `items.near`, `items.landmarks` and `items.crossed`,
 * as the plugin's crate writes them. Pure: no WASM, no DOM.
 */

/** What the menu offers to place. A kind another plugin's session adds enters `kinds.ts` under its own name. */
export type Item = 'cube' | 'model' | 'glb' | 'picture' | 'video' | 'sound' | 'landmark' | 'portal' | 'cabinet';
export const items = ['cube', 'model', 'glb', 'picture', 'video', 'sound', 'landmark', 'portal', 'cabinet'] as const satisfies readonly Item[];

/** How what is placed takes the light: lit, see-through, or shining and lighting what is near. */
export type Finish = 'matte' | 'glass' | 'light';
export const finishes = ['matte', 'glass', 'light'] as const satisfies readonly Finish[];

/** The line drawn around each side of what is placed. */
export type Edge = 'none' | 'black' | 'white';
export const edges = ['none', 'black', 'white'] as const satisfies readonly Edge[];

/** Why an item was not handed over or a part not placed: the last five, why the model in hand is not drawn. */
export type Refusal = 'level' | 'pose' | 'gone' | 'unread' | 'name' | 'nowhere' | 'busy' | 'alone' | 'place' | 'broken' | 'triangles' | 'texels' | 'materials' | 'vertices';
const refusals = [
	'level',
	'pose',
	'gone',
	'unread',
	'name',
	'nowhere',
	'busy',
	'alone',
	'place',
	'broken',
	'triangles',
	'texels',
	'materials',
	'vertices'
] as const satisfies readonly Refusal[];

/** What a drag of a handle does to the part picked. */
export type Mode = 'move' | 'rotate' | 'scale';
export const modes = ['move', 'rotate', 'scale'] as const satisfies readonly Mode[];

/** `items.hand`: whether the menu is open, the item in hand, null when none, the mode, and the paint what is placed next is made of. */
export interface Hand {
	editing: boolean;
	item: Item | null;
	mode: Mode;
	/** Index into the world's palette. */
	paint: number;
	finish: Finish;
	edge: Edge;
	/** The model in hand, by its file's asset name. Null with none taken. */
	model: string | null;
	/** Whether the model in hand is still on its way: it places a glass box until its file arrives. */
	loading: boolean;
	/** The name the next landmark bears, once one was given. */
	name: string | null;
	/** The landmark the next portal leads to, by its name in the world, once one was chosen. */
	to: number | null;
	/** How wide the next portal's rim is, of its width: 0 is none, 0.5 the rim to the middle. */
	rim: number;
	/** The cartridge the next cabinet runs and the skin it wears, by their asset names, the skin by its original's; null when none was given. */
	cart: string | null;
	skin: string | null;
}

/** How a part moves by itself, about its own axes: turns a minute, signed; how far it goes and comes back, blocks, in so many seconds; and what it turns about, from the middle of its box, in shares of its sides. */
export interface Motion {
	on: boolean;
	turn: [number, number, number];
	travel: [number, number, number];
	period_s: number;
	pivot: [number, number, number];
}

/** `items.picked`: the part picked as it stands: where, in blocks of its seat; how it is turned, degrees about its own axes; how long its sides are, in blocks; whether it is solid. */
export interface Picked {
	id: number;
	/** What kind of item it is. */
	item: Item;
	at: [number, number, number];
	rotation: [number, number, number];
	scale: [number, number, number];
	solid: boolean;
	/** Whether a 3D model is met by its shape, in place of its box; absent for anything else. */
	by_shape?: boolean;
	/** Whether a 3D model has too much in it for its shape to be told apart, so its box is met whatever `by_shape` says. */
	shapeless: boolean;
	/** How it moves by itself; absent for what never does. */
	motion?: Motion;
	/** How much it shines with its own colour: 0 lit, 1 a screen, more a lamp. */
	shine: number;
	/** How far its light goes, metres; 0 is by its size. */
	reach_m: number;
	/** Whether it is copied when asked: all but what belongs to its place, a landmark or a portal. */
	copies: boolean;
	/** Whether it is a lamp: a cube in the light finish, or a landmark. */
	lamp: boolean;
	/** Whether it is a 3D model whose file gives a light of its own, which its shine is the measure of: 1 as the file says. */
	emits: boolean;
	/** Whether it is heard: a video. Its reach is how far. */
	sound: boolean;
	/** Whether what sounds of it is silenced. */
	muted: boolean;
	/** How loud it sounds, 0 to 1. */
	volume: number;
	/** What a landmark is called. */
	name?: string;
	/** Where a portal leads: a landmark's name in the world, null when it leads nowhere. */
	to?: number | null;
	/** How wide a portal's rim is, of its width. */
	rim?: number;
	/** The cartridge a cabinet runs and the skin it wears, by their asset names, the skin by its original's, null when none. */
	cart?: string | null;
	skin?: string | null;
	/** Who placed it and who set it last, as the world knew them then: each left out where nobody is known, offline, until the world named it, and `set_by` while it was never set. */
	placed_by?: Someone;
	set_by?: Someone;
}

/** Someone who changed a part: their name in the world then, and whether they came as a visitor, with a name anyone could have taken. */
export interface Someone {
	name: string;
	visitor: boolean;
}

/** Reads someone who changed a part, or nothing. */
function someone(value: unknown): Someone | undefined {
	if (typeof value !== 'object' || value === null) return undefined;
	const { name, visitor } = value as Record<string, unknown>;
	return typeof name === 'string' && typeof visitor === 'boolean' ? { name, visitor } : undefined;
}

const isItem = (value: unknown): value is Item => items.some((item) => item === value);

/** Reads a `hand` event. Null for one that is not a hand. */
export function parseHand(event: Record<string, unknown>): Hand | null {
	const { editing, item, paint } = event;
	if (typeof editing !== 'boolean') return null;
	if (item !== null && !isItem(item)) return null;
	if (typeof paint !== 'number') return null;
	const mode = modes.find((mode) => mode === event.mode);
	const finish = finishes.find((finish) => finish === event.finish);
	const edge = edges.find((edge) => edge === event.edge);
	if (!mode || !finish || !edge) return null;
	const model = typeof event.model === 'string' ? event.model : null;
	const loading = event.loading === true;
	const name = typeof event.name === 'string' ? event.name : null;
	const to = typeof event.to === 'number' ? event.to : null;
	const rim = typeof event.rim === 'number' ? event.rim : 0;
	const cart = typeof event.cart === 'string' ? event.cart : null;
	const skin = typeof event.skin === 'string' ? event.skin : null;
	return { editing, item, mode, paint, finish, edge, model, loading, name, to, rim, cart, skin };
}

const isVector = (value: unknown): value is [number, number, number] =>
	Array.isArray(value) && value.length === 3 && value.every((n) => typeof n === 'number');

/** Reads how a part moves, or nothing. */
function motionOf(value: unknown): Motion | undefined {
	if (typeof value !== 'object' || value === null) return undefined;
	const { on, turn, travel, period_s, pivot } = value as Record<string, unknown>;
	if (typeof on !== 'boolean' || !isVector(turn) || !isVector(travel) || typeof period_s !== 'number' || !isVector(pivot)) return undefined;
	return { on, turn, travel, period_s, pivot };
}

/** Reads a `picked` event: the part picked, or null when none is, or when the event is no part. */
export function parsePicked(event: Record<string, unknown>): Picked | null {
	const { id, item, at, rotation, scale, solid, by_shape, shapeless, shine, reach_m, copies, lamp, emits, sound, muted, volume, name, to, rim, cart, skin, placed_by, set_by } = event;
	if (typeof id !== 'number' || !isItem(item)) return null;
	if (!isVector(at) || !isVector(rotation) || !isVector(scale) || typeof solid !== 'boolean' || typeof shine !== 'number' || typeof reach_m !== 'number' || typeof lamp !== 'boolean') return null;
	const picked: Picked = { id, item, at, rotation, scale, solid, shapeless: shapeless === true, shine, reach_m, copies: copies === true, lamp, emits: emits === true, sound: sound === true, muted: muted === true, volume: typeof volume === 'number' ? volume : 1 };
	if (typeof name === 'string') picked.name = name;
	if (typeof by_shape === 'boolean') picked.by_shape = by_shape;
	const motion = motionOf(event.motion);
	if (motion) picked.motion = motion;
	if ('to' in event) picked.to = typeof to === 'number' ? to : null;
	if (typeof rim === 'number') picked.rim = rim;
	if ('cart' in event) picked.cart = typeof cart === 'string' ? cart : null;
	if ('skin' in event) picked.skin = typeof skin === 'string' ? skin : null;
	const placed = someone(placed_by);
	const set = someone(set_by);
	if (placed) picked.placed_by = placed;
	if (set) picked.set_by = set;
	return picked;
}

/** `items.landmarks`: one landmark of the world: its name in the world, what it is called, its paint, how far in metres, null on another body, the place code that takes a body to it, and whether it is this person's home and a favourite. */
export interface LandmarkOne {
	id: number;
	name: string;
	paint: number;
	away_m: number | null;
	place: string;
	/** Where this person is born when the page opens with no place. */
	home: boolean;
	favourite: boolean;
}

/** Reads a `landmarks` event: the landmarks of the world, the home first, then the favourites, then the rest, each nearest first. Null for one that is no chart. */
export function parseLandmarks(event: Record<string, unknown>): LandmarkOne[] | null {
	const { landmarks } = event;
	if (!Array.isArray(landmarks)) return null;
	const rows: LandmarkOne[] = [];
	for (const row of landmarks) {
		if (typeof row !== 'object' || row === null) return null;
		const { id, name, paint, away_m, place, home, favourite } = row as Record<string, unknown>;
		if (typeof id !== 'number' || typeof name !== 'string' || typeof paint !== 'number' || typeof place !== 'string') return null;
		rows.push({ id, name, paint, away_m: typeof away_m === 'number' ? away_m : null, place, home: home === true, favourite: favourite === true });
	}
	return rows;
}

/** `items.near`: one part near the body: its name, what kind of item it is, how far in metres, its paint and whether it is solid. */
export interface NearOne {
	id: number;
	item: Item;
	away_m: number;
	paint: number;
	solid: boolean;
	/** What its builder calls it, when named. */
	name?: string;
}

/** Reads a `near` event: the parts near the body, nearest first. Null for one that is no list. */
export function parseNear(event: Record<string, unknown>): NearOne[] | null {
	const { near } = event;
	if (!Array.isArray(near)) return null;
	const rows: NearOne[] = [];
	for (const row of near) {
		if (typeof row !== 'object' || row === null) return null;
		const { id, item, away_m, paint, solid, name } = row as Record<string, unknown>;
		if (typeof id !== 'number' || !isItem(item) || typeof away_m !== 'number' || typeof paint !== 'number' || typeof solid !== 'boolean') return null;
		const one: NearOne = { id, item, away_m, paint, solid };
		if (typeof name === 'string') one.name = name;
		rows.push(one);
	}
	return rows;
}

/** The reset's ring over the game played while Start is held: how far it has closed, and the game's middle on the view. */
export interface Resetting {
	closed: number;
	/** Fractions of the view from its left and its top. */
	x: number;
	y: number;
}

/** Reads a `reset` event. Null once the ring is gone, or for one that is no ring. */
export function parseReset(event: Record<string, unknown>): Resetting | null {
	const { closed, x, y } = event;
	if (typeof closed !== 'number' || typeof x !== 'number' || typeof y !== 'number') return null;
	return { closed, x, y };
}

/** The picture viewed: what its builder calls it, where it lies on the view, fractions from its top left, and how near it is seen, times as large as whole. */
export interface Viewing {
	name: string | null;
	at: [left: number, top: number, right: number, bottom: number];
	near: number;
}

/** Reads a `viewing` event. Null once none is viewed, or for one that is no view. */
export function parseViewing(event: Record<string, unknown>): Viewing | null {
	const { part, name, at, near } = event;
	if (typeof part !== 'number' || typeof near !== 'number' || !Array.isArray(at) || at.length !== 4 || !at.every((n) => typeof n === 'number')) return null;
	return { name: typeof name === 'string' ? name : null, at: [at[0], at[1], at[2], at[3]], near };
}

/** Reads a `refused` event. Null for a reason this front end has no words for. */
export function parseRefused(event: Record<string, unknown>): Refusal | null {
	return refusals.find((reason) => reason === event.reason) ?? null;
}

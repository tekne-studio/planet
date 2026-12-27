import { expect, test } from 'bun:test';
import { Keep } from './keep';

const bytes = async (file: Blob) => [...new Uint8Array(await file.arrayBuffer())];

test('a game a build brings is served from the build where this version ships another', async () => {
	const served = new Map<string, string>();
	const keep = new Keep((name, url) => served.set(name, url));
	keep.ships('asset://bb.wasm', '/assets/carts/bb.wasm');
	expect(keep.holds('asset://aa.wasm')).toBe(false);

	keep.give('aa.wasm', new Blob([new Uint8Array([1, 2, 3])]));
	expect(await bytes(await (await fetch(served.get('aa.wasm')!)).blob())).toEqual([1, 2, 3]);
	expect(await bytes(await keep.read('asset://aa.wasm'))).toEqual([1, 2, 3]);
	expect(served.get('bb.wasm')).toBe('/assets/carts/bb.wasm');
	keep.free();
});

test('a file the page ships already is served from there, and one unknown is refused', async () => {
	const served: string[] = [];
	const keep = new Keep((_name, url) => served.push(url));
	keep.ships('asset://bb.wasm', '/assets/carts/bb.wasm');
	keep.give('bb.wasm', new Blob([new Uint8Array([1])]));
	expect(served).toEqual(['/assets/carts/bb.wasm']);
	await expect(keep.read('asset://cc.wasm')).rejects.toThrow('unreachable');
});

test('a file given is named by its content, and one of no kind a world takes is refused', async () => {
	const keep = new Keep(() => {});
	const png = new Blob([new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])]);
	const asset = await keep.upload(png);
	expect(asset).toMatch(/^asset:\/\/[0-9a-f]{64}\.png$/);
	expect(keep.holds(asset)).toBe(true);
	await expect(keep.upload(new Blob(['none']))).rejects.toThrow('kind');
	keep.free();
});

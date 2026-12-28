import { afterEach, expect, test } from 'bun:test';
import { asked, Space } from './space';

const real = globalThis.fetch;
afterEach(() => void (globalThis.fetch = real));

/** A mundos that answers each call in turn, and what it was asked. */
function mundos(...answers: [number, unknown][]) {
	const calls: string[] = [];
	globalThis.fetch = (async (url: string, init: RequestInit) => {
		calls.push(`${init.method} ${url.replace('https://m.example/api/spaces', '')}`);
		const [status, body] = answers.shift()!;
		return new Response(body === null ? null : JSON.stringify(body), { status });
	}) as unknown as typeof fetch;
	return calls;
}

const never = () => Promise.reject(new Error('no limit was met'));
const opened = () => Space.open('https://m.example', 'sp1', 'pass');

test('the address names a space, and carries a pass only from the door', () => {
	expect(asked({ search: '?space=ab1&lang=pt', hash: '#space=a.b-c.d_e' })).toEqual({ id: 'ab1', pass: 'a.b-c.d_e' });
	expect(asked({ search: '?space=ab1', hash: '' })).toEqual({ id: 'ab1', pass: null });
	expect(asked({ search: '', hash: '#space=a.b.c' })).toBeNull();
	expect(asked({ search: '?space=../x', hash: '' })).toBeNull();
});

test('a save sends what is missing alone, and the next one says what it was opened from', async () => {
	const calls = mundos([200, { name: 'Home', manifest: 'one' }], [200, { missing: ['b.png'] }], [204, null], [200, { manifest: 'two' }], [200, { manifest: 'three' }]);
	const space = await opened();
	const files = new Map([
		['a.png', new Blob(['a'])],
		['b.png', new Blob(['b'])]
	]);
	await space.save({ head: new Blob(['head']), files }, never);
	await space.save({ head: new Blob(['head']), files }, never);
	expect(calls).toEqual(['GET /sp1', 'POST /sp1/save?from=one', 'PUT /pieces/b.png', 'POST /sp1/save?from=one', 'POST /sp1/save?from=two']);
});

test('a refusal is its code, and a refused save leaves what the next compares with', async () => {
	const calls = mundos([200, { name: 'Home', manifest: 'one' }], [409, { error: 'changed' }], [409, { error: 'changed' }]);
	const space = await opened();
	const saving = { head: new Blob(['head']), files: new Map() };
	await expect(space.save(saving, never)).rejects.toThrow('changed');
	await expect(space.save(saving, never)).rejects.toThrow('changed');
	expect(calls.slice(1)).toEqual(['POST /sp1/save?from=one', 'POST /sp1/save?from=one']);
});

test('a space never saved has no file to fetch', async () => {
	const calls = mundos([200, { name: 'Home', manifest: '' }]);
	const space = await opened();
	expect(await space.file()).toBeNull();
	expect(calls).toEqual(['GET /sp1']);
});

test('past the limit nothing is sent until a space is chosen, and every step then names it', async () => {
	const full = { why: 'too_many' };
	const calls = mundos([200, { name: '', manifest: '' }], [200, { full }], [200, { missing: ['a.png'] }], [204, null], [200, { full: { why: 'moved' } }], [200, { manifest: 'new' }]);
	const space = await opened();
	const met: object[] = [];
	const chosen = [
		{ id: 'old', seen: 'x' },
		{ id: 'other', seen: 'y' }
	];
	await space.save({ head: new Blob(['head']), files: new Map([['a.png', new Blob(['a'])]]) }, async (said) => {
		met.push(said);
		return chosen.shift()!;
	});
	expect(met).toEqual([full, { why: 'moved' }]);
	expect(calls.slice(1)).toEqual(['POST /sp1/save?from=', 'POST /sp1/save?from=&over=old&seen=x', 'PUT /pieces/a.png', 'POST /sp1/save?from=&over=old&seen=x', 'POST /sp1/save?from=&over=other&seen=y']);
});

test('a limit answered with a file, or with none, saves nothing', async () => {
	for (const way of ['file', 'back'] as const) {
		const calls = mundos([200, { name: '', manifest: '' }], [200, { full: {} }]);
		const space = await opened();
		await expect(space.save({ head: new Blob(['head']), files: new Map() }, async () => way)).rejects.toThrow(way);
		expect(calls.length).toBe(2);
	}
});

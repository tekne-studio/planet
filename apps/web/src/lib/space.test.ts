import { afterEach, expect, test } from 'bun:test';
import { hashOf } from './files';
import { asked, readPass, Space } from './space';

const real = globalThis.fetch;
afterEach(() => void (globalThis.fetch = real));

/** The session each call said, in turn. */
const sessions: string[] = [];

/** A mundos that answers each call in turn, and what it was asked. */
function mundos(...answers: [number, unknown][]) {
	const calls: string[] = [];
	globalThis.fetch = (async (url: string, init: RequestInit) => {
		calls.push(`${init.method} ${url.replace('https://m.example/api/spaces', '').replace(/&session=\w+/, '')}`);
		sessions.push(/&session=(\w+)/.exec(url)?.[1] ?? '');
		const [status, body] = answers.shift()!;
		if (!status) throw new TypeError('no network');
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
	await space.save({ head: new Blob(['head']), files }, 'day', never);
	await space.save({ head: new Blob(['head']), files }, 'day', never);
	expect(calls).toEqual(['GET /sp1', 'POST /sp1/save?from=one&light=day', 'PUT /pieces/b.png', 'POST /sp1/save?from=one&light=day', 'POST /sp1/save?from=two&light=day']);
});

test('a refusal is its code, and a refused save leaves what the next compares with', async () => {
	const theirs: [number, unknown] = [200, { manifest: 'theirs' }];
	const calls = mundos([200, { name: 'Home', manifest: 'one' }], [409, { error: 'changed' }], theirs, [409, { error: 'changed' }], theirs);
	const space = await opened();
	const saving = { head: new Blob(['head']), files: new Map() };
	await expect(space.save(saving, 'day', never)).rejects.toThrow('changed');
	await expect(space.save(saving, 'day', never)).rejects.toThrow('changed');
	expect(calls.slice(1).filter((call) => call.startsWith('POST'))).toEqual(['POST /sp1/save?from=one&light=day', 'POST /sp1/save?from=one&light=day']);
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
	await space.save({ head: new Blob(['head']), files: new Map([['a.png', new Blob(['a'])]]) }, 'day', async (said) => {
		met.push(said);
		return chosen.shift()!;
	});
	expect(met).toEqual([full, { why: 'moved' }]);
	expect(calls.slice(1)).toEqual(['POST /sp1/save?from=&light=day', 'POST /sp1/save?from=&light=day&over=old&seen=x', 'PUT /pieces/a.png', 'POST /sp1/save?from=&light=day&over=old&seen=x', 'POST /sp1/save?from=&light=day&over=other&seen=y']);
});

test('a limit answered with a file, or with none, saves nothing', async () => {
	for (const way of ['file', 'back'] as const) {
		const calls = mundos([200, { name: '', manifest: '' }], [200, { full: {} }]);
		const space = await opened();
		await expect(space.save({ head: new Blob(['head']), files: new Map() }, 'day', async () => way)).rejects.toThrow(way);
		expect(calls.length).toBe(2);
	}
});

test('a space opens in the light it was saved in, by day where mundos says none', async () => {
	mundos([200, { name: '', manifest: 'one', light: 'night' }], [200, { name: '', manifest: 'one' }]);
	expect((await opened()).light).toBe('night');
	expect((await opened()).light).toBe('day');
});

test('a save says the light it opens in', async () => {
	const calls = mundos([200, { name: '', manifest: 'one' }], [200, { manifest: 'one' }]);
	await (await opened()).save({ head: new Blob(['head']), files: new Map() }, 'night', never);
	expect(calls[1]).toBe('POST /sp1/save?from=one&light=night');
});

test("a save whose answer was lost is this page's own when it is found there", async () => {
	const head = new Blob(['head']);
	const lost = `${await hashOf(head)}.manifest`;
	const calls = mundos([200, { manifest: 'one' }], [0, null], [409, { error: 'changed' }], [200, { manifest: lost }], [200, { manifest: 'three' }]);
	const space = await opened();
	await expect(space.save({ head, files: new Map() }, 'day', never)).rejects.toThrow('unreachable');
	await space.save({ head: new Blob(['more']), files: new Map() }, 'day', never);
	expect(calls.at(-1)).toBe(`POST /sp1/save?from=${lost}&light=day`);
});

test('every save of one opening says one session, and another once it goes on over what was saved elsewhere', async () => {
	mundos([200, { manifest: 'one' }], [200, { manifest: 'two' }], [200, { manifest: 'three' }], [200, { manifest: 'theirs' }], [200, { manifest: 'four' }]);
	sessions.length = 0;
	const space = await opened();
	const saving = { head: new Blob(['head']), files: new Map() };
	await space.save(saving, 'day', never);
	await space.save(saving, 'day', never);
	await space.overtake();
	await space.save(saving, 'day', never);
	const [, first, second, , third] = sessions;
	expect(first).toMatch(/^\w{16,40}$/);
	expect(second).toBe(first!);
	expect(third).not.toBe(first!);
});

test('a first name past the limit takes the place of the space chosen', async () => {
	const calls = mundos([200, { name: '', manifest: 'one' }], [200, { full: { why: 'too_many' } }], [200, { name: 'Home' }]);
	const space = await opened();
	expect(await space.rename('Home', async () => ({ id: 'old', seen: 'x' }))).toBe('Home');
	expect(calls.slice(1)).toEqual(['PATCH /sp1', 'PATCH /sp1']);
});

test('what is left to send is told as it goes', async () => {
	mundos([200, { manifest: '' }], [200, { missing: ['a.png', 'b.png'] }], [204, null], [204, null], [200, { manifest: 'one' }]);
	const left: number[] = [];
	const files = new Map([
		['a.png', new Blob(['aaa'])],
		['b.png', new Blob(['b'])]
	]);
	await (await opened()).save({ head: new Blob(['head']), files }, 'day', never, (bytes) => left.push(bytes));
	expect(left).toEqual([4, 1, 0]);
});

test('a new pass is taken for this space alone, and only when it reads as one', () => {
	expect(readPass({ v: 1, type: 'pass', space: 'abc', pass: 'x.y-z_1' }, 'abc')).toBe('x.y-z_1');
	expect(readPass({ v: 1, type: 'pass', space: 'other', pass: 'x.y.z' }, 'abc')).toBeNull();
	expect(readPass({ type: 'pass', space: 'abc', pass: 'x y' }, 'abc')).toBeNull();
	expect(readPass({ type: 'chosen', space: 'abc', pass: 'x' }, 'abc')).toBeNull();
	expect(readPass(null, 'abc')).toBeNull();
});

test('who sees a space follows what is saved, published and taken out', async () => {
	const shown = { name: 'Home', manifest: 'one', light: 'day', removed: '' };
	const said = { name: 'Home', manifest: 'one', light: 'day' };
	const why = { ...shown, removed: 'an advert' };
	const calls = mundos([200, { ...said, published: null }], [204, null], [200, { manifest: 'two' }], [409, { error: 'removed' }], [200, { ...said, manifest: 'two', published: why }], [204, null]);
	const space = await opened();
	expect(space.place).toEqual({ is: 'private' });
	await space.publish();
	expect(space.place).toEqual({ is: 'published' });
	await space.save({ head: new Blob(['head']), files: new Map() }, 'day', never);
	expect(space.place).toEqual({ is: 'ahead' });
	await expect(space.publish()).rejects.toThrow('removed');
	expect(space.place).toEqual({ is: 'removed', why: 'an advert' });
	await space.unpublish();
	expect(space.place).toEqual({ is: 'private' });
	expect(calls.filter((call) => call.endsWith('/publish'))).toEqual(['POST /sp1/publish', 'POST /sp1/publish', 'DELETE /sp1/publish']);
});

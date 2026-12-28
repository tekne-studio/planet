import { afterEach, expect, test } from 'bun:test';
import { Visit, visiting } from './visit';

const real = globalThis.fetch;
afterEach(() => void (globalThis.fetch = real));

function mundos(...answers: [number, unknown][]) {
	const calls: string[] = [];
	globalThis.fetch = (async (url: string, init: RequestInit) => {
		calls.push(`${init.method ?? 'GET'} ${url.replace('https://m.example/api/published', '')} ${new Headers(init.headers).get('authorization')}`);
		const [status, body] = answers.shift()!;
		if (!status) throw new TypeError('no network');
		return new Response(JSON.stringify(body), { status });
	}) as unknown as typeof fetch;
	return calls;
}

const said = { name: 'House', author: { name: 'Ana', face: '' }, light: 'night' };

test('the address names a published space, and carries a pass only from the door', () => {
	expect(visiting({ search: '?visit=ab1&lang=pt', hash: '#visit=a.b-c.d_e' })).toEqual({ id: 'ab1', pass: 'a.b-c.d_e' });
	expect(visiting({ search: '?visit=ab1', hash: '#space=a.b.c' })).toEqual({ id: 'ab1', pass: null });
	expect(visiting({ search: '?space=ab1', hash: '#visit=a.b.c' })).toBeNull();
	expect(visiting({ search: '?visit=../x', hash: '' })).toBeNull();
});

test('a visit reads, and asks mundos for nothing else', async () => {
	const calls = mundos([200, said], [200, 'build'], [200, said]);
	const visit = await Visit.open('https://m.example', 'sp1', 'pass');
	expect([visit.name, visit.author.name, visit.light, visit.list]).toEqual(['House', 'Ana', 'night', 'https://m.example/explore/spaces']);
	expect(await (await visit.file()).text()).toBe('"build"');
	expect(await visit.gone()).toBe(false);
	expect(calls).toEqual(['GET /sp1 Bearer pass', 'GET /sp1/file Bearer pass', 'GET /sp1 Bearer pass']);
});

test('one no longer published is gone, and a silence is not', async () => {
	mundos([200, said], [404, { error: 'not_found' }], [0, null], [401, { error: 'expired' }]);
	const visit = await Visit.open('https://m.example', 'sp1', 'pass');
	expect([await visit.gone(), await visit.gone(), await visit.gone()]).toEqual([true, false, false]);
	mundos([404, { error: 'not_found' }]);
	await expect(Visit.open('https://m.example', 'sp1', 'pass')).rejects.toThrow('not_found');
});

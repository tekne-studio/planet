import { expect, test } from 'bun:test';
import { fileSaid, helloSpaces, readsHeads, readSpaces, wholeOf } from './spaces-view';

test('a space is brought in bytes, under its name', async () => {
	const said = readSpaces({ v: 1, type: 'chosen', name: 'Sala', file: new Uint8Array([1, 2, 3]).buffer });
	if (said?.type !== 'chosen' || !('file' in said)) throw new Error('not heard');
	expect(said.name).toBe('Sala');
	expect([...new Uint8Array(await said.file.arrayBuffer())]).toEqual([1, 2, 3]);
});

test('an address in place of the bytes, or any other word, says nothing', () => {
	for (const other of [
		{ v: 1, type: 'chosen', name: 'Sala', file: 'https://elsewhere.example/a.build' },
		{ v: 1, type: 'chosen', file: new ArrayBuffer(1) },
		{ v: 2, type: 'chosen', name: 'Sala', file: new ArrayBuffer(1) },
		{ v: 1, type: 'close', reason: 'other' },
		null,
		'chosen'
	])
		expect(readSpaces(other)).toBeNull();
	expect(readSpaces({ v: 1, type: 'close', reason: 'expired' })).toEqual({ type: 'close', reason: 'expired', who: '' });
	expect(readSpaces({ v: 1, type: 'close', reason: 'expired', who: 'ana' })).toEqual({ type: 'close', reason: 'expired', who: 'ana' });
});

test('a build not kept may be asked for as a file', () => {
	expect(readSpaces({ v: 1, type: 'close', reason: 'file' })).toEqual({ type: 'close', reason: 'file' });
});

test('a space may come in pieces, which this page says it reads', () => {
	expect(helloSpaces('a.b.c', 1, null, null).pieces).toBe(true);
	expect(readSpaces({ v: 1, type: 'chosen', name: 'Sala', bytes: 9 })).toEqual({ type: 'chosen', name: 'Sala', bytes: 9 });
	const bytes = new ArrayBuffer(3);
	expect(readSpaces({ v: 1, type: 'piece', bytes })).toEqual({ type: 'piece', bytes });
	expect(readSpaces({ v: 1, type: 'close', reason: 'lost' })).toEqual({ type: 'close', reason: 'lost' });
	for (const other of [
		{ v: 1, type: 'chosen', name: 'Sala', bytes: 0 },
		{ v: 1, type: 'chosen', name: 'Sala', bytes: 1.5 },
		{ v: 1, type: 'piece', bytes: 'https://elsewhere.example/a' }
	])
		expect(readSpaces(other)).toBeNull();
});

test('a view that reads heads asks for the files it lacks, and any other is given the whole', async () => {
	expect(readsHeads({ v: 1, type: 'ready', heads: true })).toBe(true);
	expect(readsHeads({ v: 1, type: 'ready' })).toBe(false);
	expect(readSpaces({ v: 1, type: 'want', name: 'aa.png' })).toEqual({ type: 'want', name: 'aa.png' });
	expect(fileSaid('aa.png', null)).toEqual({ v: 1, type: 'file', name: 'aa.png', file: null });
	const build = { head: new Blob(['head']), files: ['b', 'c'] };
	expect(await (await wholeOf(build, async (name) => new Blob([name]))).text()).toBe('headbc');
	await expect(wholeOf(build, () => Promise.reject(new Error('gone')))).rejects.toThrow('gone');
});

test('a space may come by its head, with what has the host bring its files', async () => {
	expect(helloSpaces('a.b.c', 1, null, null).asks).toBe(true);
	const said = readSpaces({ v: 1, type: 'chosen', name: 'Sala', bytes: 9, head: new ArrayBuffer(4), pass: 'p' });
	if (said?.type !== 'chosen' || !('head' in said)) throw new Error('not heard');
	expect([said.bytes, said.head.size, said.pass]).toEqual([9, 4, 'p']);
	expect(readSpaces({ v: 1, type: 'bytes', from: 4, bytes: null })).toEqual({ type: 'bytes', from: 4, bytes: null });
});

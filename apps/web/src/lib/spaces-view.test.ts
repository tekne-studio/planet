import { expect, test } from 'bun:test';
import { readSpaces } from './spaces-view';

test('a space is brought in bytes, under its name', async () => {
	const said = readSpaces({ v: 1, type: 'chosen', name: 'Sala', file: new Uint8Array([1, 2, 3]).buffer });
	if (said?.type !== 'chosen') throw new Error('not heard');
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

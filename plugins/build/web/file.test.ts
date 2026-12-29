import { describe, expect, test } from 'bun:test';
import { readFileSync } from 'node:fs';
import { Arriving, whole } from '$lib/arriving';
import type { Seam } from '$lib/plugins/plugin';
import { FORMAT, aloneFile, buildFile, buildHead, filesOf, nameOf, openFile, sendOne } from './file';
import type { Copied } from './protocol';

const copied: Copied = { cells: 9, parts: 2, cut: false, files: ['aa.webp', 'bb.png'], inside: [] };
const bytes: Record<string, number[]> = { 'asset://aa.webp': [1, 2, 3], 'asset://bb.png': [4, 5] };

/** A seam whose engine answers what it is asked with one event each, the last again, and what it was asked. */
function seamOf(...answers: [string, Record<string, unknown>][]) {
	const asked: unknown[] = [];
	const hearing = new Set<Parameters<Seam['listen']>[0]>();
	const seam = {
		listen(hear) {
			hearing.add(hear);
			return () => hearing.delete(hear);
		},
		command(kind, body) {
			asked.push([kind, body]);
			const answer = answers.length > 1 ? answers.shift()! : answers[0]!;
			for (const hear of [...hearing]) hear(...answer);
		},
		read: async (asset) => new Blob([new Uint8Array(bytes[asset])]),
		length: async (asset) => bytes[asset].length
	} as Partial<Seam> as Seam;
	return { seam, asked, hearing };
}

describe('a copy saved to a file', () => {
	test('is the head the engine writes and the bytes of each file, in order', async () => {
		const { seam, asked, hearing } = seamOf(['written', { head: btoa('\x89BLD') }]);
		const file = await buildFile(seam, copied);
		expect([...new Uint8Array(await file.arrayBuffer())]).toEqual([0x89, 0x42, 0x4c, 0x44, 1, 2, 3, 4, 5]);
		expect(asked).toEqual([['write', { lengths: [3, 2], whole: false }]]);
		expect(hearing.size).toBe(0);
	});

	test('to be kept as a space is its head alone, and none of its files is read', async () => {
		const { seam, asked } = seamOf(['written', { head: btoa('\x89BLD') }]);
		seam.read = () => Promise.reject(new Error('read'));
		const { head, files } = await buildHead(seam, copied);
		expect([head.size, files]).toEqual([4, copied.files]);
		expect(asked).toEqual([['write', { lengths: [3, 2], whole: false }]]);
	});

	test('is none when the engine refuses it', async () => {
		const { seam, hearing } = seamOf(['refused', { reason: 'size' }]);
		await expect(buildFile(seam, copied)).rejects.toThrow('size');
		expect(hearing.size).toBe(0);
	});

	test('of all that is seen alone is gathered first, and written whole', async () => {
		const { seam, asked } = seamOf(['gathered', { ...copied, files: [] }], ['written', { head: btoa('\x89BLD') }]);
		await aloneFile(seam);
		expect(asked).toEqual([
			['gather', undefined],
			['write', { lengths: [], whole: true }]
		]);
	});

	test('is named by its day', () => {
		expect(nameOf(new Date('2026-03-04T12:00:00Z'))).toBe('build-2026-03-04.build');
	});
});

describe('a build opened from a file', () => {
	// The hash of the bytes 1, 2, 3.
	const name = '039058c6f2c0cb492c533b0a4d14ef77cc0f78abccced5287d84a1a2011cfb81.png';
	const file = (inside: number[]) => new Blob([new Uint8Array(100), new Uint8Array(inside)]);
	const holds = { cells: 9, parts: 1, cut: false, files: [name], inside: [[100, 3]] };

	/** A seam whose engine asks for the whole head first, then reads it. */
	function reading(sent: string[] = [], held = false) {
		const hearing = new Set<Parameters<Seam['listen']>[0]>();
		const heads: number[] = [];
		const seam = {
			listen(hear) {
				hearing.add(hear);
				return () => hearing.delete(hear);
			},
			command(_kind, body) {
				const head = atob(body?.head as string).length;
				heads.push(head);
				for (const hear of [...hearing]) hear(...((head < 100 ? ['needs', { bytes: 100 }] : ['copied', holds]) as [string, Record<string, unknown>]));
			},
			holds: async () => held,
			bring: async (_asset: string, pass: string) => pass === 'good',
			upload: async () => {
				sent.push(name);
				return `asset://${name}`;
			}
		} as Partial<Seam> as Seam;
		return { seam, heads };
	}

	test('is read by its head, and brings the files inside', async () => {
		const { seam, heads } = reading();
		const { copied, along } = await openFile(seam, whole(file([1, 2, 3])));
		expect(heads).toEqual([48, 100]);
		expect(copied.cells).toBe(9);
		expect(along.get(name)!.bytes).toBe(3);
		expect([...new Uint8Array(await (await filesOf(along)).get(name)!.arrayBuffer())]).toEqual([1, 2, 3]);
	});

	test('is read before the files inside are here', async () => {
		const coming = new Arriving(103);
		coming.add(new ArrayBuffer(100));
		const { copied, along } = await openFile(reading().seam, coming);
		expect(copied.cells).toBe(9);
		const read = along.get(name)!.read();
		coming.add(new Uint8Array([1, 2, 3]).buffer);
		expect((await read).size).toBe(3);
	});

	test('gives no file inside that is not what its name says', async () => {
		const { along } = await openFile(reading().seam, whole(file([1, 2, 4])));
		await expect(filesOf(along)).rejects.toThrow('damaged');
	});

	test('sends the world only what it does not hold, and the file its name says', async () => {
		const carried = { bytes: 1, here: () => true, read: async () => file([1]) };
		const sent: string[] = [];
		await sendOne(reading(sent, true).seam, name, carried);
		expect(sent).toEqual([]);
		await sendOne(reading(sent).seam, name, carried);
		expect(sent).toEqual([name]);
		await expect(sendOne(reading(sent).seam, 'another.png', carried)).rejects.toThrow('kind');
	});

	test('sends no bytes of one the host brings, and reads them for one it does not', async () => {
		const sent: string[] = [];
		const unread = { bytes: 1, here: () => false, read: () => Promise.reject(new Error('read')) };
		await sendOne(reading(sent).seam, name, { ...unread, pass: 'good' });
		expect(sent).toEqual([]);
		await sendOne(reading(sent).seam, name, { ...unread, pass: 'old', read: async () => file([1]) });
		expect(sent).toEqual([name]);
	});

});

test('the format said to be read is the one the crate reads', () => {
	const crate = readFileSync(new URL('../../../crates/buildfile/src/lib.rs', import.meta.url), 'utf8');
	expect(FORMAT).toBe(Number(/pub const FORMAT: u32 = (\d+);/.exec(crate)?.[1]));
});

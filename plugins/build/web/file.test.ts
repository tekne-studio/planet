import { describe, expect, test } from 'bun:test';
import type { Seam } from '$lib/plugins/plugin';
import { buildFile, nameOf } from './file';
import type { Copied } from './protocol';

const copied: Copied = { cells: 9, parts: 2, astray: 0, cut: false, files: ['aa.webp', 'bb.png'] };
const bytes: Record<string, number[]> = { 'asset://aa.webp': [1, 2, 3], 'asset://bb.png': [4, 5] };

/** A seam whose engine answers `write` with an event, and what it was asked. */
function seamOf(answer: [string, Record<string, unknown>]) {
	const asked: unknown[] = [];
	const hearing = new Set<Parameters<Seam['listen']>[0]>();
	const seam = {
		listen(hear) {
			hearing.add(hear);
			return () => hearing.delete(hear);
		},
		command(kind, body) {
			asked.push([kind, body]);
			for (const hear of [...hearing]) hear(...answer);
		},
		read: async (asset) => new Blob([new Uint8Array(bytes[asset])])
	} as Partial<Seam> as Seam;
	return { seam, asked, hearing };
}

describe('a copy saved to a file', () => {
	test('is the head the engine writes and the bytes of each file, in order', async () => {
		const { seam, asked, hearing } = seamOf(['written', { head: btoa('\x89BLD') }]);
		const file = await buildFile(seam, copied);
		expect([...new Uint8Array(await file.arrayBuffer())]).toEqual([0x89, 0x42, 0x4c, 0x44, 1, 2, 3, 4, 5]);
		expect(asked).toEqual([['write', { lengths: [3, 2] }]]);
		expect(hearing.size).toBe(0);
	});

	test('is none when the engine refuses it', async () => {
		const { seam, hearing } = seamOf(['refused', { reason: 'size' }]);
		await expect(buildFile(seam, copied)).rejects.toThrow('size');
		expect(hearing.size).toBe(0);
	});

	test('is named by its day', () => {
		expect(nameOf(new Date('2026-03-04T12:00:00Z'))).toBe('build-2026-03-04.build');
	});
});

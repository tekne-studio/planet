import { describe, expect, test } from 'bun:test';
import { Arriving, Asked, whole } from './arriving';

const bytes = (...held: number[]) => new Uint8Array(held).buffer;
const read = async (file: Promise<Blob>) => [...new Uint8Array(await (await file).arrayBuffer())];

describe('a file on its way', () => {
	test('gives some bytes as soon as they are here, whatever follows them', async () => {
		const file = new Arriving(6);
		const first = read(file.read(1, 3));
		file.add(bytes(1, 2));
		file.add(bytes(3, 4));
		expect(await first).toEqual([2, 3]);
		expect([file.has(4), file.has(5)]).toEqual([true, false]);
		expect(file.over).toBe(false);
		file.add(bytes(5, 6));
		expect(await read(file.read(3, 5))).toEqual([4, 5]);
		expect(await read(file.read(0, 48))).toEqual([1, 2, 3, 4, 5, 6]);
		expect(file.over).toBe(true);
	});

	test('cut on the way, gives what came and refuses the rest', async () => {
		const file = new Arriving(6);
		const late = file.read(2, 6);
		file.add(bytes(1, 2, 3));
		file.end();
		await expect(late).rejects.toThrow('unreachable');
		await expect(file.read(4, 5)).rejects.toThrow('unreachable');
		expect(await read(file.read(0, 3))).toEqual([1, 2, 3]);
	});

	test('longer than it said is lost', async () => {
		const file = new Arriving(2);
		file.add(bytes(1, 2, 3));
		expect(file.over).toBe(true);
		await expect(file.read(0, 2)).rejects.toThrow('unreachable');
	});

	test('no longer wanted, stops once, and one that is all here has nothing to stop', () => {
		let stopped = 0;
		const file = new Arriving(2, () => stopped++);
		file.leave();
		file.leave();
		expect(stopped).toBe(1);
		const here = new Arriving(1, () => stopped++);
		here.add(bytes(1));
		here.leave();
		expect(stopped).toBe(1);
	});
});

test('a file from the disk is read the same way', async () => {
	const file = whole(new Blob([bytes(1, 2, 3)]));
	expect(file.size).toBe(3);
	expect(await read(file.read(1, 9))).toEqual([2, 3]);
});

test('of a file asked for by its parts, the head is here and the rest is what comes', async () => {
	const asked: number[][] = [];
	let left = 0;
	const file = new Asked(6, new Blob([bytes(1, 2)]), 'a pass', (from, to) => asked.push([from, to]), () => left++);
	expect(await read(file.read(0, 2))).toEqual([1, 2]);
	expect([file.has(2), file.has(3), asked]).toEqual([true, false, []]);
	const [one, two] = [file.read(2, 4), file.read(4, 6)];
	expect(asked).toEqual([
		[2, 4],
		[4, 6]
	]);
	file.answer(4, bytes(5, 6));
	file.answer(2, null);
	expect(await read(two)).toEqual([5, 6]);
	await expect(one).rejects.toThrow('unreachable');
	const late = file.read(2, 4);
	file.leave();
	file.leave();
	await expect(late).rejects.toThrow('unreachable');
	await expect(file.read(2, 4)).rejects.toThrow('unreachable');
	expect(left).toBe(1);
});

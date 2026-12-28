import { expect, test } from 'bun:test';
import { Refused } from './instance';
import { AGAIN_MS, Portraits } from './portraits';

/** Pictures answered in turn by these codes, null for one kept. */
function sent(...codes: (string | null)[]) {
	const [tried, said, waited]: [Blob[], boolean[], number[]] = [[], [], []];
	const portraits = new Portraits(
		async (picture) => {
			tried.push(picture);
			const code = codes.shift() ?? null;
			if (code) throw new Refused(code);
		},
		(left) => said.push(left),
		async (ms) => waited.push(ms)
	);
	return { portraits, tried, said, waited };
}

test('a picture nobody answered for is sent again, and nothing is said once it goes', async () => {
	const { portraits, tried, said, waited } = sent('unreachable', 'bucket_down');
	await portraits.take(new Blob(['a']));
	expect([tried.length, waited, said]).toEqual([3, AGAIN_MS.slice(0, 2), [false]]);
});

test('one that never goes is said, and sent when the person asks', async () => {
	const { portraits, tried, said } = sent(...Array(AGAIN_MS.length + 1).fill('unreachable'));
	await portraits.take(new Blob(['a']));
	expect([tried.length, said]).toEqual([AGAIN_MS.length + 1, [false, true]]);
	portraits.again();
	await Bun.sleep(0);
	expect([tried.length, said]).toEqual([AGAIN_MS.length + 2, [false, true, false]]);
	portraits.again();
	expect(tried.length).toBe(AGAIN_MS.length + 2);
});

test('one refused is said at once, and a newer picture takes the place of one on its way', async () => {
	const refused = sent('large_file');
	await refused.portraits.take(new Blob(['a']));
	expect([refused.waited, refused.said]).toEqual([[], [false, true]]);

	const { portraits, tried, said } = sent('unreachable');
	const [older, newer] = [new Blob(['a']), new Blob(['b'])];
	await Promise.all([portraits.take(older), portraits.take(newer)]);
	expect(tried).toEqual([older, newer]);
	expect(said).toEqual([false, false]);
});

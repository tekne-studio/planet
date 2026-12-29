import { describe, expect, test } from 'bun:test';
import { Refused } from '$lib/instance';
import type { Along, Carried } from './file';
import { Following, type Follow } from './following';

/** A world that answers each file sent with the codes set for it, one a try, then takes it; and what it was sent, in order. */
function world(answers: Record<string, string[]> = {}) {
	const [here, tries, waits] = [[] as string[], [] as string[], [] as number[]];
	const kept = new Set<string>();
	const seam = {
		holds: async (asset: string) => kept.has(asset),
		bring: async () => false,
		async upload(file: Blob) {
			const name = await file.text();
			tries.push(name);
			const code = answers[name]?.shift();
			if (code) throw new Refused(code);
			kept.add(`asset://${name}`);
			return `asset://${name}`;
		}
	};
	const said: (Follow | null)[] = [];
	const following = new Following(
		seam,
		(name) => here.push(name),
		(now) => said.push(now),
		async (ms) => void waits.push(ms)
	);
	return { following, said, tries, here, waits };
}

/** Files of a build by name and weight, each saying its name; those `late` are not here before they are read, and those `lost` never come. */
function build(files: Record<string, number>, { late = [] as string[], lost = [] as string[] } = {}): Along {
	const file = (name: string, bytes: number): Carried => ({
		bytes,
		here: () => !late.includes(name) && !lost.includes(name),
		read: async () => {
			if (lost.includes(name)) throw new Refused('unreachable');
			return new Blob([name]);
		}
	});
	return new Map(Object.entries(files).map(([name, bytes]) => [name, file(name, bytes)]));
}

const settled = () => new Promise((go) => setTimeout(go, 5));

describe('the files of a build that was kept', () => {
	test('go smallest first among those here, each said once it is there', async () => {
		const { following, said, tries, here } = world();
		let done = 0;
		following.add(build({ film: 90, late: 1, big: 20, small: 5 }, { late: ['late'] }), () => done++);
		expect(following.now).toEqual({ count: 4, come: 0, stopped: false, again: true });
		await settled();
		expect(tries).toEqual(['small', 'big', 'film', 'late']);
		expect(here).toEqual(tries);
		expect(said.map((now) => now?.come ?? null)).toEqual([0, 1, 2, 3, null, null]);
		expect(done).toBe(1);
	});

	test('go two at once and no more, and a long one holds up none of the others', async () => {
		const going = new Map<string, () => void>();
		let most = 0;
		const seam = {
			holds: async () => false,
			upload: async () => 'asset://none',
			bring: (asset: string) =>
				new Promise<boolean>((done) => {
					const name = asset.slice('asset://'.length);
					going.set(name, () => done(going.delete(name)));
					most = Math.max(most, going.size);
				})
		};
		const here: string[] = [];
		const following = new Following(seam, (name) => here.push(name));
		following.add(new Map([...build({ film: 1, a: 2, b: 3, c: 4 })].map(([name, file]) => [name, { ...file, pass: 'good' }])));
		for (const name of ['a', 'b', 'c', 'film']) {
			expect(following.now?.stopped).toBe(false);
			going.get(name)!();
			await settled();
		}
		expect([here, most]).toEqual([['a', 'b', 'c', 'film'], 2]);
		expect(following.now).toBeNull();
	});

	test('one the world holds already is said to be there, and not sent', async () => {
		const { following, tries, here } = world();
		following.add(build({ a: 1 }));
		await settled();
		following.add(build({ a: 1 }));
		await settled();
		expect(tries).toEqual(['a']);
		expect(here).toEqual(['a', 'a']);
	});

	test('are asked again while the world cannot take them, and then wait for the person', async () => {
		const down = () => Array(9).fill('unreachable');
		const { following, tries, waits, here } = world({ a: down(), b: down() });
		let done = 0;
		following.add(build({ a: 1, b: 2 }), () => done++);
		await settled();
		expect(tries).toHaveLength(14);
		expect(waits).toEqual([1000, 2000, 4000, 8000, 15_000, 30_000]);
		expect(following.now).toEqual({ count: 2, come: 0, stopped: true, again: true });
		expect(done).toBe(0);
		following.again();
		await settled();
		expect(following.now).toBeNull();
		expect(here).toEqual(['a', 'b']);
		expect(done).toBe(1);
	});

	test('stop at once when the login ran out, and go on from there', async () => {
		const { following, tries, waits } = world({ b: ['key'] });
		following.add(build({ a: 1, b: 2, c: 3 }));
		await settled();
		// c had set out as a landed.
		expect([tries, waits]).toEqual([['a', 'b', 'c'], []]);
		expect(following.now).toEqual({ count: 3, come: 2, stopped: true, again: true });
		following.again();
		await settled();
		expect(tries).toEqual(['a', 'b', 'c', 'b']);
		expect(following.now).toBeNull();
	});

	test('one that will not go is set aside, never said to be there, and the others go on', async () => {
		const { following, here, waits } = world({ game: ['contract'] });
		following.add(build({ game: 1, gone: 3, b: 2 }, { lost: ['gone'] }));
		await settled();
		expect([here, waits]).toEqual([['b'], []]);
		expect(following.now).toEqual({ count: 3, come: 1, stopped: true, again: false });
		following.dismiss();
		expect(following.now).toBeNull();
	});

	test('of two builds are counted together, a file of both once', async () => {
		const { following, tries } = world();
		following.add(build({ a: 1, b: 2 }));
		following.add(build({ b: 2, c: 3 }));
		expect(following.now).toMatchObject({ count: 3, come: 0 });
		await settled();
		expect(tries).toEqual(['a', 'b', 'c']);
	});

	test('of a build undone go no further, and those of another do', async () => {
		const { following, tries, here } = world();
		following.add(build({ a: 1, b: 2, c: 3 }));
		following.only(new Set(['c']));
		await settled();
		expect(tries).toEqual(['a', 'b', 'c']);
		expect(here).toEqual(['c']);
		expect(following.now).toBeNull();
	});

	test('stop with the page', async () => {
		const { following, tries, here } = world();
		following.add(build({ a: 1, b: 2 }));
		following.stop();
		await settled();
		expect([tries, here]).toEqual([['a', 'b'], []]);
	});
});

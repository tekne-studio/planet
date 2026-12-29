import { expect, test } from 'bun:test';
import { setAside, takeAside, type Aside, type Shelf } from './aside';

const build: Aside = { head: new Blob(['build']), files: [], cover: null, format: 4, who: 'ana' };

function tab() {
	const held = new Map<string, string>();
	return { getItem: (name: string) => held.get(name) ?? null, setItem: (name: string, value: string) => void held.set(name, value), removeItem: (name: string) => void held.delete(name) };
}

function shelf(): Shelf {
	const held = new Map<string, Aside>();
	return {
		put: async (name, aside) => void held.set(name, aside),
		take: async (name) => {
			const aside = held.get(name) ?? null;
			held.delete(name);
			return aside;
		}
	};
}

test('a build set aside comes back once, to the tab that left it', async () => {
	const [mine, other, on] = [tab(), tab(), shelf()];
	expect(await setAside(build, () => mine, on)).toBe(true);
	expect(await takeAside(() => other, on)).toBeNull();
	expect(await takeAside(() => mine, on)).toBe(build);
	expect(await takeAside(() => mine, on)).toBeNull();
});

test('a browser that keeps nothing says so, and the build is not taken for set aside', async () => {
	const full: Shelf = { put: () => Promise.reject(new Error('full')), take: () => Promise.reject(new Error('blocked')) };
	const mine = tab();
	expect(await setAside(build, () => mine, full)).toBe(false);
	expect(mine.getItem('planet.aside')).toBeNull();
	const blocked = () => {
		throw new Error('blocked');
	};
	expect(await setAside(build, blocked, shelf())).toBe(false);
	expect(await takeAside(blocked, shelf())).toBeNull();
});

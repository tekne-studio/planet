import { expect, test } from 'bun:test';
import { functions, named } from './names';

const text = (word: string) => [word.length, ...new TextEncoder().encode(word)];
const section = (id: number, ...bytes: number[]) => [id, bytes.length, ...bytes];
/** One function imported and two of its own, the last with no name. */
const FILE = new Uint8Array([
	...[0, 97, 115, 109, 1, 0, 0, 0],
	...section(1, 1, 0x60, 0, 0),
	...section(2, 1, ...text('m'), ...text('f'), 0, 0),
	...section(3, 2, 0, 0),
	...section(10, 2, 2, 0, 0x0b, 3, 0, 0x01, 0x0b),
	...section(0, ...text('name'), 1, 9, 2, 0, ...text('in'), 1, ...text('go'))
]);

test('a stack says its functions by name, the imported ones counted', () => {
	const fns = functions(FILE);
	const { from, to } = fns.get(1)!;
	expect([to - from, fns.get(1)!.name, fns.get(2)!.name, fns.has(0)]).toEqual([2, 'go', null, false]);
	const at = `at http://here/e.wasm:wasm-function[1]:0x${from.toString(16)}`;
	expect(named(`Error\n ${at}\n at page.js:3`, fns)).toEqual({ text: `Error\n ${at} go\n at page.js:3`, strange: 0 });
	expect(named('wasm-function[1]', fns).text).toBe('wasm-function[1] go');
});

test('a place outside the function is told of as of another build', () => {
	const fns = functions(FILE);
	const past = `wasm-function[1]:0x${fns.get(1)!.to.toString(16)}`;
	expect(named(`${past} wasm-function[9]`, fns)).toEqual({ text: `${past} (of another build) wasm-function[9] (of another build)`, strange: 2 });
});

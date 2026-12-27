// Says by name the functions of the engine a browser's stack says by number:
// the page ships it without their names (`wasm.ts`), and a number is the same
// function in the engine with them, made here from the last `wasm` build.
// Build the commit the stack comes from first. Each number is held against
// the place in the file the browser says beside it, which falls outside that
// function in the engine of another commit: that is said, never named wrong.
//   bun run wasm
//   bun run names < stack.txt     (or `pbpaste | bun run names`)
import { existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { $ } from 'bun';
import { ROOT } from './lib';
import { leb128 } from './roms';

const BUILT = `${ROOT}/target/wasm32-unknown-unknown/release/shell_web.wasm`;

/** A function's name, null where the file gives none, and where its body stands in the file. */
type Fn = { name: string | null; from: number; to: number };

/** The functions of a WebAssembly file by number, those it imports counted first and left out. */
export function functions(file: Uint8Array): Map<number, Fn> {
	const imported = WebAssembly.Module.imports(new WebAssembly.Module(file as BufferSource)).filter(({ kind }) => kind === 'function').length;
	const found = new Map<number, Fn>();
	const names = new Map<number, string>();
	const text = (at: number): [string, number] => {
		const [length, from] = leb128(file, at);
		return [new TextDecoder().decode(file.subarray(from, from + length)), from + length];
	};
	for (let at = 8; at < file.length; ) {
		const [size, body] = leb128(file, at + 1);
		const end = body + size;
		if (file[at] === 10) {
			let [count, from] = leb128(file, body);
			for (let number = imported; count > 0; count--, number++) {
				const [length, start] = leb128(file, from);
				found.set(number, { name: null, from: start, to: start + length });
				from = start + length;
			}
		} else if (file[at] === 0) {
			let [title, part] = text(body);
			while (title === 'name' && part < end) {
				const [length, start] = leb128(file, part + 1);
				// Part 1 of the names is the functions'.
				if (file[part] === 1) {
					let [count, from] = leb128(file, start);
					for (; count > 0; count--) {
						const [number, after] = leb128(file, from);
						const [name, next] = text(after);
						names.set(number, name);
						from = next;
					}
				}
				part = start + length;
			}
		}
		at = end;
	}
	for (const [number, fn] of found) fn.name = names.get(number) ?? null;
	return found;
}

/** `stack` with the name after each number, and how many are of another build. */
export function named(stack: string, fns: Map<number, Fn>): { text: string; strange: number } {
	let strange = 0;
	const text = stack.replace(/wasm-function\[(\d+)\](?::0x([0-9a-f]+))?/gi, (frame, number: string, place?: string) => {
		const fn = fns.get(Number(number));
		const at = place === undefined ? fn?.from : Number.parseInt(place, 16);
		if (!fn || at === undefined || at < fn.from || at >= fn.to) {
			strange++;
			return `${frame} (of another build)`;
		}
		return `${frame} ${fn.name ?? '(no name)'}`;
	});
	return { text, strange };
}

if (import.meta.main) {
	if (!existsSync(BUILT)) throw new Error('No browser build here: run `bun run wasm` first.');
	const out = mkdtempSync(`${tmpdir()}/names-`);
	try {
		await $`wasm-bindgen --target web --out-dir ${out} ${BUILT}`;
		const { text, strange } = named(await Bun.stdin.text(), functions(readFileSync(`${out}/shell_web_bg.wasm`)));
		console.log(text.trimEnd());
		if (strange > 0) {
			console.error(`${strange} of another build: check out the commit the stack comes from, and \`bun run wasm\` there.`);
			process.exitCode = 1;
		}
	} finally {
		rmSync(out, { recursive: true, force: true });
	}
}

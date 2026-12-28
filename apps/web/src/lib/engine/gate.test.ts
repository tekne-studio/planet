import { expect, test } from 'bun:test';
import { Gate } from './gate';

test('an engine that lives answers, and its errors are the asker\'s', () => {
	const gate = new Gate(() => {});
	expect(gate.ask(() => 1, 0)).toBe(1);
	expect(() => gate.ask(() => { throw new Error('refused'); }, 0)).toThrow('refused');
});

test('an engine that ended is asked nothing, and the page is told once', () => {
	let told = 0;
	let asked = 0;
	const gate = new Gate(() => told++);
	const command = gate.quiet((_: string) => asked++);
	command('before');
	gate.end();
	gate.end();
	command('after');
	expect(gate.ask(() => ++asked, -1)).toBe(-1);
	expect([told, asked]).toEqual([1, 1]);
});

test('the ask an engine ends on throws nothing at the page', () => {
	const gate = new Gate(() => {});
	const trap = () => {
		gate.end();
		throw new WebAssembly.RuntimeError('unreachable');
	};
	expect(gate.ask(trap, 'otherwise')).toBe('otherwise');
	expect(() => gate.quiet(trap)()).not.toThrow();
});

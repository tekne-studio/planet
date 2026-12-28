import { describe, expect, test } from 'bun:test';
import { closeOf, fitOf, saidBy, viewAddress } from './framed';

describe('viewAddress', () => {
	test('names the world, the language and the theme beside what the address says', () => {
		const address = viewAddress('https://host.example/view?a=b', 'oficina.example:8443', 'pt', 'dark');
		expect(address?.href).toBe('https://host.example/view?a=b&host=oficina.example%3A8443&lang=pt&theme=dark');
	});

	test('is null for no view and for what no frame opens', () => {
		for (const view of ['', '/view', 'javascript:alert(1)', 'data:text/html,x']) expect(viewAddress(view, 'h', 'en', 'dark')).toBeNull();
	});
});

test('only a message of this version is heard, and only a close with a known reason closes', () => {
	for (const other of [null, 'ready', { type: 'ready' }, { v: 2, type: 'ready' }, { v: 1 }]) expect(saidBy(other)).toBeNull();
	expect(closeOf({ v: 1, type: 'close', reason: 'done' })).toEqual({ type: 'close', reason: 'done' });
	expect(closeOf({ v: 1, type: 'close', reason: 'bored' })).toBeNull();
	expect(closeOf({ v: 1, type: 'ready' })).toBeNull();
});

test('a view says how much it needs in a height and whether it is wide, and nothing else sizes the window', () => {
	expect(fitOf({ v: 1, type: 'fits', height: 180, wide: false })).toEqual({ height: 180, wide: false });
	for (const height of [0, -1, Infinity, NaN, '180', undefined]) expect(fitOf({ v: 1, type: 'fits', height, wide: true })).toBeNull();
	expect(fitOf({ v: 1, type: 'fits', height: 180 })).toBeNull();
	expect(fitOf({ v: 1, type: 'ready', height: 180, wide: true })).toBeNull();
});

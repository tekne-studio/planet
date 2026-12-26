import { describe, expect, test } from 'bun:test';
import { hello, readView, viewAddress } from './avatar-view';

describe('viewAddress', () => {
	test('names the world, the language and the theme beside what the address says', () => {
		const address = viewAddress('https://host.example/view?a=b', 'oficina.example:8443', 'pt', 'dark');
		expect(address?.href).toBe('https://host.example/view?a=b&host=oficina.example%3A8443&lang=pt&theme=dark');
	});

	test('is null for no view and for what no frame opens', () => {
		for (const view of ['', '/view', 'javascript:alert(1)', 'data:text/html,x']) expect(viewAddress(view, 'h', 'en', 'dark')).toBeNull();
	});
});

describe('readView', () => {
	test('reads the three messages of the view', () => {
		expect(readView({ v: 1, type: 'ready' })).toEqual({ type: 'ready' });
		expect(readView({ v: 1, type: 'chosen', avatar: 'https://a.example/a.vrm', proof: 'p' })).toEqual({
			type: 'chosen',
			avatar: 'https://a.example/a.vrm',
			proof: 'p'
		});
		expect(readView({ v: 1, type: 'close', reason: 'expired' })).toEqual({ type: 'close', reason: 'expired' });
	});

	test('hears nothing in anything else', () => {
		const others: unknown[] = [
			null,
			'ready',
			{ type: 'ready' },
			{ v: 2, type: 'ready' },
			{ v: 1, type: 'wear' },
			{ v: 1, type: 'chosen', avatar: 'a' },
			{ v: 1, type: 'chosen', avatar: 1, proof: 'p' },
			{ v: 1, type: 'close', reason: 'bored' },
			hello('t', '')
		];
		for (const other of others) expect(readView(other)).toBeNull();
	});
});

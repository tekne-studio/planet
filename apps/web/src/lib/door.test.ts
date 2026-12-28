import { describe, expect, test } from 'bun:test';
import { arrival, pass } from './door';

function at(address: { search?: string; hash?: string; host?: string }) {
	const kept = new Map<string, string>();
	globalThis.sessionStorage = {
		getItem: (name: string) => kept.get(name) ?? null,
		setItem: (name: string, value: string) => void kept.set(name, value),
		removeItem: (name: string) => void kept.delete(name)
	} as unknown as Storage;
	let left = '';
	globalThis.location = { search: '', hash: '', host: 'oficina.example', ...address, replace: (to: string) => (left = to) } as unknown as Location;
	return () => left;
}

describe('arrival', () => {
	test('reads the identity alone, as a door that knows no view says it', () => {
		at({ hash: '#identity=a.b.c' });
		expect(arrival()).toEqual({ identity: 'a.b.c', view: null, spaces: null, address: '/' });
	});

	test('and the token of the avatar view beside it, never in it', () => {
		at({ hash: '#identity=a.b.c&view=d.e.f' });
		expect(arrival()).toEqual({ identity: 'a.b.c', view: 'd.e.f', spaces: null, address: '/' });
	});

	test('and the token of the spaces, with the avatar view\'s or without it', () => {
		at({ hash: '#identity=a.b.c&view=d.e.f&spaces=g.h.i' });
		expect(arrival()).toEqual({ identity: 'a.b.c', view: 'd.e.f', spaces: 'g.h.i', address: '/' });
		at({ hash: '#identity=a.b.c&spaces=g.h.i' });
		expect(arrival()).toEqual({ identity: 'a.b.c', view: null, spaces: 'g.h.i', address: '/' });
	});

	test('is null for a place', () => {
		at({ hash: '#4-K7M42Q' });
		expect(arrival()).toBeNull();
	});
});

describe('pass', () => {
	test('asks for each view only when told to', () => {
		const left = at({});
		pass('https://host.example/enter', { view: false, spaces: false });
		expect(left()).toBe('https://host.example/enter?host=oficina.example');
		pass('https://host.example/enter', { view: true, spaces: false });
		expect(left()).toBe('https://host.example/enter?host=oficina.example&view=1');
		pass('https://host.example/enter', { view: true, spaces: true });
		expect(left()).toBe('https://host.example/enter?host=oficina.example&view=1&spaces=1');
	});
});

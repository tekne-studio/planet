import { describe, expect, test } from 'bun:test';
import { hello, readView } from './avatar-view';

describe('readView', () => {
	test('reads what was chosen, and the asking to close', () => {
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

import { expect, test } from 'bun:test';
import { readExchange } from './exchange-view';

test('the view says which space leaves, or how it was left, and nothing else is heard', () => {
	const seen = `${'a'.repeat(64)}.manifest`;
	expect(readExchange({ v: 1, type: 'chosen', id: 'ab1', seen })).toEqual({ id: 'ab1', seen });
	expect(readExchange({ v: 1, type: 'close', reason: 'file' })).toBe('file');
	expect(readExchange({ v: 1, type: 'close', reason: 'done' })).toBe('back');
	for (const wrong of [null, 'chosen', { type: 'chosen', id: 'a', seen }, { v: 1, type: 'chosen', id: 'a&over=b', seen }, { v: 1, type: 'chosen', id: 'a' }]) expect(readExchange(wrong)).toBeNull();
});

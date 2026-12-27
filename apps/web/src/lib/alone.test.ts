import { expect, test } from 'bun:test';
import { handed } from './alone';

test('an address hands over a blob of its own origin, and nothing else', () => {
	const origin = 'https://a.example';
	expect(handed('#blob:https://a.example/1-2', origin)).toBe('blob:https://a.example/1-2');
	expect(handed('', origin)).toBeNull();
	expect(handed('#https://a.example/api/world', origin)).toBeNull();
	expect(handed('#blob:https://a.example.evil/1-2', origin)).toBeNull();
});

import { expect, test } from 'bun:test';
import { clearOf } from './clear';

const box = (left: number, top: number, right: number, bottom: number) => ({ left, top, right, bottom });

test('a panel along the foot of a phone leaves what is over it, under the row across the top', () => {
	expect(clearOf([390, 844], box(16, 480, 374, 828), 100)).toEqual([0, 100, 390, 480]);
});

test('a panel at a side of a tablet leaves what is beside it', () => {
	expect(clearOf([1024, 768], box(16, 70, 296, 700), 56)).toEqual([296, 56, 1024, 768]);
	expect(clearOf([1024, 768], box(728, 70, 1008, 700), 56)).toEqual([0, 56, 728, 768]);
});

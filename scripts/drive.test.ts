import { expect, test } from 'bun:test';
import { keyOf, mediaOf, same, steps } from './drive';
import { CLOCK, clock, reel } from './film';

const only = (line: string) => steps(line)[0].step;

test('a script is read a line at a time, and what is no step is an error that names its line', () => {
	const script = '# a walk\nkeep avatar "ada"\n\nuntil "Build" 90\n  click "Say \\"hi\\""\nkey ShiftLeft+KeyW 2\n';
	expect(steps(script).map(({ step }) => step)).toEqual([
		{ does: 'keep', name: 'avatar', value: 'ada' },
		{ does: 'until', name: 'Build', seconds: 90 },
		{ does: 'click', name: 'Say "hi"', seconds: 10 },
		{ does: 'key', codes: ['ShiftLeft', 'KeyW'], seconds: 2 }
	]);
	expect(only('click 640 360')).toEqual({ does: 'point', x: 640, y: 360 });
	expect(only('first "Bring *"')).toEqual({ does: 'first', name: 'Bring *', seconds: 10 });
	expect(only('media 11')).toEqual({ does: 'media', count: 11, seconds: 60 });
	expect(only('enter')).toEqual({ does: 'enter' });
	expect(only('look 300 -40')).toEqual({ does: 'look', x: 300, y: -40 });
	for (const [wrong, line] of [
		['wait 1\nclick Build', 'line 2'],
		['key W 1', '"W" is no key'],
		['wait 1\nkeep avatar "ada"', 'line 2'],
		['wait', 'line 1']
	]) {
		expect(() => steps(wrong)).toThrow(line);
	}
});

test('a key is said as the browser says it', () => {
	expect(keyOf('KeyW')).toEqual({ key: 'w', number: 87, bit: 0 });
	expect(keyOf('Digit6')).toEqual({ key: '6', number: 54, bit: 0 });
	expect(keyOf('ShiftRight')).toEqual({ key: 'Shift', number: 16, bit: 8 });
	expect(() => keyOf('Shift')).toThrow('no key');
});

test('a file of a build is known by its name, wherever it is read from', () => {
	const [one, two, other] = ['a', 'b', 'c'].map((digit) => digit.repeat(64));
	const got = [
		`https://world.example/files/${one}.png`,
		`https://store.example/planets/w1/${one}.png`,
		`https://store.example/planets/w1/${two}.mp4?at=0`,
		`https://world.example/files/${other}.glb`,
		'https://world.example/'
	];
	expect(mediaOf(`\x89BLD ${one}.png ${two}.mp4`, got)).toEqual(new Set([one, two]));
});

test('a name is the same however the style writes it', () => {
	expect(same('  SAVE THIS\n PLANET ', 'Save this planet')).toBe(true);
	expect(same('Builds', 'Build')).toBe(false);
	expect(same('Bringing the media, 8 of 11. Stay.', 'Bringing *')).toBe(true);
	expect(same('Build (32 m)', 'Build (32 *')).toBe(true);
});

test('a film shows each frame until the next, the first from the start and the last to the end', () => {
	const frames = [
		{ file: 'a', at: 0.4 },
		{ file: 'b', at: 1.5 }
	];
	expect(reel(frames, 4).split('\n').slice(1, -1)).toEqual([
		"file 'a'",
		'duration 1.500',
		"file 'b'",
		'duration 2.500',
		"file 'b'"
	]);
});

test('the clock writes the time it is given', () => {
	const { width, height } = CLOCK;
	const lit = (tenths: number) => clock(tenths).reduce((sum, value, at) => sum + Number(at % 4 === 0 && value === 255), 0);
	expect(clock(0).length).toBe(width * height * 4);
	expect(lit(18)).toBeGreaterThan(lit(11));
	expect(clock(123)).not.toEqual(clock(124));
});

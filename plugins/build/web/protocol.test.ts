import { describe, expect, test } from 'bun:test';
import { parseBrought, parseCopied, parseCuts, parseHand, parseHistory, parseOver, parseRefused, parseStroke, parseTrying, parseWaits, parseWithin } from './protocol';

describe('building at the seam', () => {
	test('reads the hand, with a tool or without', () => {
		const look = { finish: 'glass', edge: 'white', stairs: { way: 'auto', width: 4, depth: 2, steps: null } };
		expect(parseHand({ type: 'build.hand', tool: 'paint', paint: 4, platform: 16, ...look })).toEqual({ tool: 'paint', paint: 4, platform: 16, ...look });
		expect(parseHand({ tool: null, paint: 0, platform: 8, ...look })).toEqual({ tool: null, paint: 0, platform: 8, ...look });
		expect(parseHand({ tool: 'volume', paint: 0, platform: 8, ...look })?.tool).toBe('volume');
	});

	test('reads the build being tried, and what those kept still wait for', () => {
		expect(parseTrying({ type: 'build.trying', now: { adjusts: true } })).toEqual({ adjusts: true });
		expect(parseTrying({ now: null })).toBeNull();
		expect(parseWaits({ type: 'build.waits', files: ['aa.png'] })).toEqual(new Set(['aa.png']));
		expect(parseWaits({ files: 'aa.png' })).toBeNull();
	});

	test('refuses what is no hand', () => {
		const look = { finish: 'matte', edge: 'none' };
		expect(parseHand({ tool: 'hammer', paint: 0, platform: 8, ...look })).toBeNull();
		expect(parseHand({ tool: 'create', paint: '0', platform: 8, ...look })).toBeNull();
		expect(parseHand({ tool: 'create', paint: 0, ...look })).toBeNull();
		expect(parseHand({ tool: 'create', paint: 0, platform: 8, finish: 'wood', edge: 'none' })).toBeNull();
		expect(parseHand({ tool: 'create', paint: 0, platform: 8 })).toBeNull();
	});

	test('reads why a platform was refused, and what there is to take back', () => {
		expect(parseRefused({ type: 'build.refused', reason: 'sea' })).toBe('sea');
		expect(parseRefused({ reason: 'weather' })).toBeNull();
		expect(parseHistory({ type: 'build.history', undo: true, redo: false })).toEqual({ undo: true, redo: false });
		expect(parseHistory({ undo: 1, redo: 0 })).toBeNull();
	});

	test('reads what stands within a reach, counted or not yet', () => {
		const now = { cells: 9120, parts: 3, landmarks: 2, portals: 1, empty: 0 };
		expect(parseWithin({ type: 'build.within', now })).toEqual(now);
		expect(parseWithin({ type: 'build.within', now: { ...now, cells: null } })?.cells).toBeNull();
		expect(parseWithin({ type: 'build.within', now: null })).toBeNull();
		expect(parseWithin({ type: 'build.within', now: { ...now, portals: undefined } })).toBeNull();
	});

	test('reads the cut set, or that none is', () => {
		const now = { height: 14, most: 60, cells: 252, parts: 1 };
		expect(parseCuts({ type: 'build.cuts', now })).toEqual(now);
		expect(parseCuts({ now: null })).toBeNull();
		expect(parseCuts({ now: { height: '14' } })).toBeNull();
	});

	test('reads whether a volume stands under the body', () => {
		expect(parseOver({ type: 'build.over', volume: true })).toBe(true);
		expect(parseOver({ volume: false })).toBe(false);
		expect(parseOver({ volume: 'yes' })).toBeNull();
		expect(parseRefused({ reason: 'empty' })).toBe('empty');
	});

	test('reads what was copied', () => {
		const copied = { cells: 9, parts: 1, cut: true, files: ['a.png'] };
		expect(parseCopied({ type: 'build.copied', ...copied })).toEqual({ ...copied, inside: [] });
		expect(parseCopied({ ...copied, files: [3] })).toBeNull();
		expect(parseCopied({ ...copied, cut: undefined })).toBeNull();
		expect(parseRefused({ reason: 'far' })).toBe('far');
		expect(parseCopied({ ...copied, inside: [[48, 9]] })?.inside).toEqual([[48, 9]]);
		expect(parseCopied({ ...copied, inside: [48] })).toBeNull();
	});

	test('reads the build in hand, and that it is down', () => {
		const now = { quarters: 1, by: [0, -2, 3], footing: 'pillars', stood: true, pillars: true, held: false, ready: false, refusal: 'sea' };
		expect(parseBrought({ now })).toEqual(now as ReturnType<typeof parseBrought> & object);
		expect(parseBrought({ now: null })).toBeNull();
		expect(parseBrought({ now: { ...now, footing: 'sky' } })).toBeNull();
		expect(parseBrought({ now: { ...now, pillars: undefined } })).toBeNull();
		expect(parseBrought({ now: { ...now, stood: undefined } })).toBeNull();
	});

	test('reads how many cells a stroke covers, and that none is drawn', () => {
		expect(parseStroke({ type: 'build.stroke', size: [12, 1, 5] })).toEqual([12, 1, 5]);
		expect(parseStroke({ size: null })).toBeNull();
		expect(parseStroke({ size: [12, 1] })).toBeNull();
	});
});

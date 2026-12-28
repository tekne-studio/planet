import { expect, test } from 'bun:test';
import { AGAIN_MS, LONGEST_MS, REST_MS, Saver, type Standing } from './saver';

/** A saver on a clock moved by hand: what it saved and when, and what it said. */
function bench() {
	let [now, next] = [0, 1];
	const timers = new Map<number, { at: number; run: () => void }>();
	const answers: (string | Error)[] = [];
	const saves: number[] = [];
	const said: string[] = [];
	const it = { stands: 'a', asked: false };
	const settle = async () => {
		for (let n = 0; n < 10; n++) await Promise.resolve();
	};
	const saver = new Saver(
		async (asked) => {
			saves.push(now);
			it.asked = asked;
			const mark = it.stands;
			const answer = answers.shift();
			if (answer instanceof Error) throw answer;
			return mark;
		},
		(standing: Standing) => said.push('why' in standing ? `${standing.is} ${standing.why}` : standing.is),
		{
			now: () => now,
			after: (ms, run) => {
				timers.set(next, { at: now + ms, run });
				return next++ as unknown as ReturnType<typeof setTimeout>;
			},
			drop: (timer) => void timers.delete(timer as unknown as number)
		}
	);
	const pass = async (ms: number) => {
		const until = now + ms;
		for (;;) {
			const [id, due] = [...timers].filter(([, t]) => t.at <= until).sort(([, a], [, b]) => a.at - b.at)[0] ?? [];
			if (!due) break;
			timers.delete(id!);
			now = due.at;
			due.run();
			await settle();
		}
		now = until;
	};
	const change = (mark: string) => {
		it.stands = mark;
		saver.changed(mark);
	};
	saver.opened('a');
	return { saver, saves, said, answers, pass, change, it };
}

test('it saves a little after the last change, once', async () => {
	const { saves, said, pass, change } = bench();
	change('b');
	await pass(REST_MS - 1);
	change('c');
	await pass(REST_MS - 1);
	expect(saves).toEqual([]);
	await pass(1);
	expect(saves).toEqual([2 * REST_MS - 1]);
	await pass(LONGEST_MS);
	expect(saves.length).toBe(1);
	expect(said).toEqual(['kept', 'saving', 'saving', 'kept']);
});

test('while someone goes on building, no change waits longer than that', async () => {
	const { saves, pass, change } = bench();
	for (let n = 0; n < 50; n++) {
		change(`m${n}`);
		await pass(1_000);
	}
	expect(saves[0]).toBe(LONGEST_MS);
	expect(saves[1]! - saves[0]!).toBeLessThanOrEqual(LONGEST_MS + 1_000);
});

test('a change taken back is saved already', async () => {
	const { saver, saves, pass, change } = bench();
	change('b');
	change('a');
	await pass(LONGEST_MS);
	expect(saves).toEqual([]);
	expect(saver.done).toBe(true);
});

test('what changes under a save is saved after it, one at a time', async () => {
	const { saver, saves, pass, change } = bench();
	change('b');
	const first = saver.now();
	change('c');
	const second = saver.now();
	expect(saves.length).toBe(1);
	await first;
	expect(await second).toBe(true);
	expect(saves.length).toBe(2);
	await pass(LONGEST_MS);
	expect(saves.length).toBe(2);
});

test('with no answer it is tried again, each time after longer, whatever is built, and the count begins anew', async () => {
	const { saver, saves, said, answers, pass, change } = bench();
	answers.push(...Array.from({ length: 4 }, () => new Error('unreachable')));
	change('b');
	await pass(REST_MS);
	change('c');
	for (const ms of [...AGAIN_MS, AGAIN_MS.at(-1)!]) await pass(ms);
	const [s, l, m] = AGAIN_MS;
	expect(saves).toEqual([0, s, s + l, s + l + m, s + l + 2 * m].map((at) => at + REST_MS));
	expect(said.at(-1)).toBe('kept');
	answers.push(new Error('unreachable'));
	change('d');
	await pass(REST_MS + AGAIN_MS[0]);
	expect(saver.done).toBe(true);
});

test('a refusal waits for the next change', async () => {
	const { saves, said, answers, pass, change } = bench();
	answers.push(new Error('no_room'));
	change('b');
	await pass(10 * LONGEST_MS);
	expect([saves.length, said.at(-1)]).toEqual([1, 'refused no_room']);
	change('c');
	await pass(REST_MS);
	expect([saves.length, said.at(-1)]).toEqual([2, 'kept']);
});

test('one that changed elsewhere is held until the person says, and then what stands is saved', async () => {
	const { saver, saves, said, answers, pass, change, it } = bench();
	answers.push(new Error('changed'));
	change('b');
	await pass(REST_MS);
	change('c');
	await pass(10 * LONGEST_MS);
	expect(await saver.now(true)).toBe(false);
	expect([saves.length, said.at(-1)]).toEqual([1, 'held changed']);
	expect(await saver.resume()).toBe(true);
	expect([saves.length, it.asked, said.at(-1)]).toEqual([2, true, 'kept']);
});

test('opened again over what held it, it is what is kept', async () => {
	const { saver, saves, answers, pass, change } = bench();
	answers.push(new Error('changed'));
	change('b');
	await pass(REST_MS);
	saver.opened('z');
	change('y');
	await pass(REST_MS);
	expect(saves.length).toBe(2);
});

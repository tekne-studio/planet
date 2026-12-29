// A page used as a person uses it: a script of steps, a line each, played in
// the headless browser with the mouse, the keys and what the page calls its
// own things. `bun run webshot --drive <file>` plays one.
//   keep avatar "ada"       a choice this browser keeps, before the page opens
//   until "Build"           waits for something the page calls so, 60 s at most
//   until "Build" 120       the same, that many seconds
//   gone "Bringing *"       waits for it to leave; a * stands for whatever is there
//   ready "Place" 120       waits until it could be clicked
//   click "Build"           clicks the one thing by that name, once it is there, enabled and in sight
//   first "Bring *"         clicks the first of the things by that name
//   file "From a file"      clicks it, and gives the file of `--file` to the chooser it opens
//   click 640 360           clicks a point of the page, in its pixels
//   key Escape              gives the mouse back to the page, where the view has it
//   key KeyW 1.5            holds a key, by the browser's name for it (KeyboardEvent.code), for so long
//   key ShiftLeft+KeyW 2    holds several
//   look 300 -40            turns the view: after a click on it, which gives it the mouse, or with a tool in hand
//   type "hello"            types into what has the focus, in place of what it says
//   wait 2                  seconds, where the page says nothing to wait for
//   shot built              a picture, beside the last one and by this name
//   say "Now we build"      what the film says under the page from here on; "" for nothing
//   took "In hand: {s} s"   says how long it was since the last click, and prints it
//   enter                   leaves and comes in anew, by the address `--enter` gives, nothing of the site's cached
//   media 4                 waits until the page got so many of the files `--file` brings, since it was entered
//   # a line for whoever reads
import type { Chrome } from './chrome';

export type Step =
	| { does: 'keep'; name: string; value: string }
	| { does: 'until' | 'gone' | 'ready' | 'click' | 'first'; name: string; seconds: number }
	| { does: 'media'; count: number; seconds: number }
	| { does: 'enter' }
	| { does: 'point' | 'look'; x: number; y: number }
	| { does: 'key'; codes: string[]; seconds: number }
	| { does: 'type' | 'shot' | 'say' | 'took' | 'file'; text: string }
	| { does: 'wait'; seconds: number };

/** A step with the line it was written on, to be said as it is played. */
export type Line = { said: string; step: Step };

const NAME = '"(?:[^"\\\\]|\\\\.)*"';
const NUMBER = '-?\\d+(?:\\.\\d+)?';
const text = (quoted: string) => JSON.parse(quoted) as string;
const LONGEST = 60;
/** How long a click waits for its thing to be there and to take it. */
const CLICK_WAITS = 10;

/** What each line may be, and the step it is. */
const LINES: [RegExp, (...words: string[]) => Step][] = [
	[RegExp(`^keep ([\\w.-]+) (${NAME})$`), (name, value) => ({ does: 'keep', name, value: text(value) })],
	[
		RegExp(`^(until|gone|ready|click|first) (${NAME})(?: (\\d+))?$`),
		(does, name, seconds) => ({
			does: does as 'until',
			name: text(name),
			seconds: Number(seconds ?? (does === 'click' || does === 'first' ? CLICK_WAITS : LONGEST))
		})
	],
	[
		/^media (\d+)(?: (\d+))?$/,
		(count, seconds) => ({ does: 'media', count: Number(count), seconds: Number(seconds ?? LONGEST) })
	],
	[/^enter$/, () => ({ does: 'enter' })],
	[
		RegExp(`^(click|look) (${NUMBER}) (${NUMBER})$`),
		(does, x, y) => ({ does: does === 'look' ? 'look' : 'point', x: Number(x), y: Number(y) })
	],
	[
		RegExp(`^key (\\w+(?:\\+\\w+)*)(?: (${NUMBER}))?$`),
		(codes, seconds) => ({ does: 'key', codes: codes.split('+'), seconds: Number(seconds ?? 0.08) })
	],
	[RegExp(`^(type|say|took|file) (${NAME})$`), (does, said) => ({ does: does as 'type', text: text(said) })],
	[/^shot ([\w-]+)$/, (name) => ({ does: 'shot', text: name })],
	[RegExp(`^wait (${NUMBER})$`), (seconds) => ({ does: 'wait', seconds: Number(seconds) })]
];

/** The steps a file writes, or an error that names the line that is none. */
export function steps(file: string): Line[] {
	const read: Line[] = [];
	for (const [at, raw] of file.split('\n').entries()) {
		const said = raw.trim();
		if (!said || said.startsWith('#')) continue;
		const [, step] = LINES.find(([shape]) => shape.test(said)) ?? [];
		if (!step) throw new Error(`line ${at + 1} is no step: ${said}`);
		const [, ...words] = LINES.find(([shape]) => shape.test(said))![0].exec(said)!;
		const one = step(...words);
		if (one.does === 'keep' && read.some(({ step }) => step.does !== 'keep')) {
			throw new Error(`line ${at + 1}: what is kept comes before the page opens, so before any other step`);
		}
		if (one.does === 'key') one.codes.forEach(keyOf);
		read.push({ said, step: one });
	}
	return read;
}

const NAMED: Record<string, [key: string, code: number]> = {
	Space: [' ', 32],
	Enter: ['Enter', 13],
	Escape: ['Escape', 27],
	Tab: ['Tab', 9],
	Backspace: ['Backspace', 8],
	Delete: ['Delete', 46],
	ArrowLeft: ['ArrowLeft', 37],
	ArrowUp: ['ArrowUp', 38],
	ArrowRight: ['ArrowRight', 39],
	ArrowDown: ['ArrowDown', 40]
};
/** Each modifier's key, its number, and its bit among an event's modifiers. */
const HELD: Record<string, [key: string, code: number, bit: number]> = {
	Alt: ['Alt', 18, 1],
	Control: ['Control', 17, 2],
	Meta: ['Meta', 91, 4],
	Shift: ['Shift', 16, 8]
};

/** What the browser says of a key by its code: the key it writes, its old number, and its bit when it is a modifier. */
export function keyOf(code: string): { key: string; number: number; bit: number } {
	const held = HELD[code.replace(/(Left|Right)$/, '')];
	if (held && /(Left|Right)$/.test(code)) return { key: held[0], number: held[1], bit: held[2] };
	const named = NAMED[code];
	if (named) return { key: named[0], number: named[1], bit: 0 };
	const [, letter] = /^(?:Key([A-Z])|Digit\d)$/.exec(code) ?? [];
	if (letter) return { key: letter.toLowerCase(), number: letter.charCodeAt(0), bit: 0 };
	const [, digit] = /^Digit(\d)$/.exec(code) ?? [];
	if (digit) return { key: digit, number: digit.charCodeAt(0), bit: 0 };
	throw new Error(`"${code}" is no key by the browser's name for it, as KeyW, Digit1, Space or ShiftLeft are`);
}

/** Something on the page by the name it has for whoever cannot see it, and the target of the browser it is in. */
type Named = { session?: string; name: string; node: number; role: string; disabled: boolean };

/**
 * A name as it is compared: a style that writes in capitals changes what the
 * browser says of a thing, and a script is written by what the page's text is.
 */
const plain = (name: string) => name.trim().replace(/\s+/g, ' ').toLowerCase();

/** Whether a thing's name is the one a script says, where a * stands for anything. */
export function same(name: string, said: string): boolean {
	const parts = plain(said)
		.split('*')
		.map((part) => part.replace(/[.*+?^${}()|[\]\\]/g, '\\$&'));
	return RegExp(`^${parts.join('.*')}$`).test(plain(name));
}

/** What a click is meant for, where a text inside or beside it says the same. */
const USED = new Set([
	...['button', 'link', 'checkbox', 'radio', 'switch', 'slider', 'tab', 'option', 'treeitem'],
	...['textbox', 'searchbox', 'combobox', 'spinbutton', 'menuitem', 'menuitemcheckbox', 'menuitemradio', 'DisclosureTriangle']
]);

/** The point of an element that is meant to be clicked, unless something else is over it. */
const IN_SIGHT = `function () {
	const own = this.nodeType === 1 ? this : this.parentElement;
	const box = own.getBoundingClientRect();
	const hit = own.getRootNode().elementFromPoint(box.x + box.width / 2, box.y + box.height / 2);
	return !!hit && (own.contains(hit) || hit.contains(own) || hit.closest('label')?.control === own);
}`;

const LOOK_STEPS = 20;

/**
 * Which files of a build are at these addresses. A file is named by the hash of
 * its bytes, and a build says the names of those it brings: so it is known
 * wherever it is read from, a world or the store behind it.
 */
export function mediaOf(build: string, addresses: Iterable<string>): Set<string> {
	const names = [...addresses].flatMap((address) => new URL(address).pathname.match(/[0-9a-f]{64}(?=\.\w+$)/) ?? []);
	return new Set(names.filter((name) => build.includes(name)));
}

/** What a script needs of the browser its page is in. */
export type Stage = {
	/** The pages framed from other sites, each a target of its own: its session, by the frame it fills. */
	frames: ReadonlyMap<string, string>;
	size: { width: number; height: number };
	/** How a number is written, as the page's language does. */
	lang: string;
	/** The file a chooser is given; empty for none. */
	file: string;
	shot(name: string): Promise<void>;
	/** What the film says from now on. */
	say(text: string): void;
	/** Comes in anew. */
	enter(): Promise<void>;
	/** Every address that answered since the page was entered, with no error. */
	answered(): Iterable<string>;
	/** The input whose chooser opened last, once; null while none did. */
	chooser(): number | null;
};

/** Plays steps on a page. */
export function driver({ send }: Pick<Chrome, 'send'>, stage: Stage) {
	const { frames, size } = stage;
	/** When the last click was let go. */
	let clicked = 0;

	/** Everything on the page and in its frames that has a name. */
	async function things(): Promise<Named[]> {
		const found: Named[] = [];
		for (const session of [undefined, ...frames.values()]) {
			const { frameTree } = await send('Page.getFrameTree', {}, session);
			const ids: string[] = [];
			const walk = (tree: any) => {
				if (!tree) return;
				ids.push(tree.frame.id);
				tree.childFrames?.forEach(walk);
			};
			walk(frameTree);
			for (const frameId of ids) {
				// a frame of another site answers in its own target alone
				const { nodes = [] } = await send('Accessibility.getFullAXTree', { frameId }, session);
				for (const node of nodes) {
					if (node.ignored || !node.name?.value?.trim() || !node.backendDOMNodeId) continue;
					found.push({
						session,
						name: node.name.value,
						node: node.backendDOMNodeId,
						role: node.role?.value ?? '',
						disabled: !!node.properties?.some((p: any) => p.name === 'disabled' && p.value.value)
					});
				}
			}
		}
		return found;
	}

	const called = async (name: string) => (await things()).filter((n) => same(n.name, name));

	/** That nothing has this name, and what a script could have meant. */
	async function nothing(name: string): Promise<string> {
		const used = (await things()).filter((n) => USED.has(n.role)).map((n) => `"${n.name}"`);
		return `nothing is called "${name}", among ${[...new Set(used)].join(', ') || 'nothing to use'}`;
	}

	async function until(done: () => Promise<string | null>, seconds: number): Promise<void> {
		const end = performance.now() + seconds * 1000;
		for (;;) {
			const why = await done();
			if (why === null) return;
			if (performance.now() > end) throw new Error(`${why}, after ${seconds} s`);
			await Bun.sleep(100);
		}
	}

	/** Where a frame of another site begins on the page. */
	async function origin(session?: string): Promise<[number, number]> {
		const frame = [...frames].find(([, of]) => of === session)?.[0];
		if (!frame) return [0, 0];
		const { backendNodeId } = await send('DOM.getFrameOwner', { frameId: frame });
		const { model } = await send('DOM.getBoxModel', { backendNodeId });
		return [model.content[0], model.content[1]];
	}

	/** Where the pointer is: a view that has the mouse turns by how far it moved, not by where it went. */
	let pointer: [number, number] = [0, 0];
	function mouse(type: string, x: number, y: number, more = {}) {
		pointer = [x, y];
		return send('Input.dispatchMouseEvent', { type, x, y, ...more });
	}

	/** Whether the view has the mouse: a click then is the view's, wherever it is made. */
	async function taken(): Promise<boolean> {
		const asked = { expression: 'document.pointerLockElement !== null', returnByValue: true };
		return (await send('Runtime.evaluate', asked)).result?.value === true;
	}

	async function press(x: number, y: number) {
		await mouse('mouseMoved', x, y);
		await mouse('mousePressed', x, y, { button: 'left', buttons: 1, clickCount: 1 });
		await Bun.sleep(60);
		await mouse('mouseReleased', x, y, { button: 'left', buttons: 0, clickCount: 1 });
		clicked = performance.now();
	}

	/** The middle of the one thing by this name, or the `first` of them, or why it cannot be clicked yet. */
	async function middle(name: string, first: boolean): Promise<[number, number] | string> {
		if (await taken()) return 'the view has the mouse, and "key Escape" gives it back';
		const all = await called(name);
		const used = all.filter((n) => USED.has(n.role));
		// a text and what holds it say the same: with nothing to use, the text itself is clicked
		const meant = used.length ? used : all.filter((n) => n.role === 'StaticText');
		const [one, ...more] = meant;
		if (!one) return nothing(name);
		if (more.length && !first) return `${meant.length} things are called "${name}"`;
		if (one.disabled) return `"${name}" is disabled`;
		const node = { backendNodeId: one.node };
		await send('DOM.scrollIntoViewIfNeeded', node, one.session);
		const { quads } = await send('DOM.getContentQuads', node, one.session);
		const { object } = await send('DOM.resolveNode', node, one.session);
		if (!quads?.length || !object) return `"${name}" is not in sight`;
		const seen = await send(
			'Runtime.callFunctionOn',
			{ objectId: object.objectId, functionDeclaration: IN_SIGHT, returnByValue: true },
			one.session
		);
		if (!seen.result?.value) return `"${name}" is under something else`;
		const [x0, y0] = await origin(one.session);
		const quad: number[] = quads[0];
		const mean = (from: number) => (quad[from] + quad[from + 2] + quad[from + 4] + quad[from + 6]) / 4;
		return [x0 + mean(0), y0 + mean(1)];
	}

	/** Where to click a thing, once it can be. */
	async function place(name: string, seconds: number, first = false): Promise<[number, number]> {
		let at: [number, number] | string = '';
		await until(async () => (typeof (at = await middle(name, first)) === 'string' ? at : null), seconds);
		return at as unknown as [number, number];
	}

	async function key(codes: string[], seconds: number) {
		// The browser takes this Escape for itself, before any page hears of it.
		if (codes.join() === 'Escape' && (await taken())) {
			await send('Runtime.evaluate', { expression: 'document.exitPointerLock()' });
			return until(async () => ((await taken()) ? 'the view keeps the mouse' : null), CLICK_WAITS);
		}
		let modifiers = 0;
		const say = (type: string, code: string) => {
			const { key, number, bit } = keyOf(code);
			modifiers = type === 'keyDown' ? modifiers | bit : modifiers & ~bit;
			// only a key that writes says a text, and none does under Control, Alt or Meta
			const typed = type === 'keyDown' && !(modifiers & 7) && (key.length === 1 ? key : key === 'Enter' ? '\r' : undefined);
			const text = typed && modifiers & 8 ? typed.toUpperCase() : typed;
			return send('Input.dispatchKeyEvent', {
				...{ type, code, key: text && key.length === 1 ? text : key, modifiers },
				...{ windowsVirtualKeyCode: number, ...(text && { text }) }
			});
		};
		for (const code of codes) await say('keyDown', code);
		await Bun.sleep(seconds * 1000);
		for (const code of [...codes].reverse()) await say('keyUp', code);
	}

	/**
	 * Turns the view as a person does: by moving the mouse where a click has
	 * given it to the view, else by dragging with the second button, which
	 * turns it while a tool is in hand.
	 */
	async function look(dx: number, dy: number) {
		const moves = await taken();
		const [x, y] = moves ? pointer : [size.width / 2, size.height / 2];
		const held = moves ? {} : { button: 'right', buttons: 2 };
		if (!moves) {
			await mouse('mouseMoved', x, y);
			await mouse('mousePressed', x, y, { ...held, clickCount: 1 });
		}
		for (let at = 1; at <= LOOK_STEPS; at++) {
			await mouse('mouseMoved', x + (dx * at) / LOOK_STEPS, y + (dy * at) / LOOK_STEPS, held);
			await Bun.sleep(16);
		}
		if (!moves) await mouse('mouseReleased', x + dx, y + dy, { button: 'right', buttons: 0, clickCount: 1 });
	}

	return async function play(step: Step): Promise<void> {
		switch (step.does) {
			case 'keep':
				return;
			case 'until':
				return until(async () => ((await called(step.name)).length ? null : nothing(step.name)), step.seconds);
			case 'gone':
				return until(async () => ((await called(step.name)).length ? `"${step.name}" is still there` : null), step.seconds);
			case 'ready':
				return void (await place(step.name, step.seconds));
			case 'click':
				return press(...(await place(step.name, step.seconds)));
			case 'first':
				return press(...(await place(step.name, step.seconds, true)));
			case 'file': {
				if (!stage.file) throw new Error('a chooser wants a file: say which with --file');
				await send('Page.setInterceptFileChooserDialog', { enabled: true });
				await press(...(await place(step.text, CLICK_WAITS)));
				let input: number | null = null;
				await until(async () => ((input = stage.chooser()) === null ? 'no chooser opened' : null), CLICK_WAITS);
				const { error } = await send('DOM.setFileInputFiles', { files: [stage.file], backendNodeId: input });
				if (error) throw new Error(`the chooser did not take the file: ${error.message}`);
				return send('Page.setInterceptFileChooserDialog', { enabled: false });
			}
			case 'media': {
				if (!stage.file) throw new Error('media are those of a file: say which with --file');
				const build = Buffer.from(await Bun.file(stage.file).arrayBuffer()).toString('latin1');
				return until(async () => {
					const came = mediaOf(build, stage.answered()).size;
					return came >= step.count ? null : `the page got ${came} of the file's media, not ${step.count}`;
				}, step.seconds);
			}
			case 'enter':
				return stage.enter();
			case 'say':
				return stage.say(step.text);
			case 'took': {
				const seconds = (performance.now() - clicked) / 1000;
				const said = new Intl.NumberFormat(stage.lang, { minimumFractionDigits: 1, maximumFractionDigits: 1 }).format(seconds);
				return stage.say(step.text.replace('{s}', said));
			}
			case 'point':
				return press(step.x, step.y);
			case 'look':
				return look(step.x, step.y);
			case 'key':
				return key(step.codes, step.seconds);
			case 'type':
				await send('Runtime.evaluate', { expression: 'document.activeElement?.select?.()' });
				return void (await send('Input.insertText', { text: step.text }));
			case 'wait':
				return Bun.sleep(step.seconds * 1000);
			case 'shot':
				return stage.shot(step.text);
		}
	};
}

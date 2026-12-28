// Stops the engine on purpose in a page of the running dev server, in a
// headless Chrome of its own, and holds the page to what it owes then: its
// words once, the engine asked nothing more, and a console that keeps the
// first panic and nothing after it. The build is the one that ships: what is
// broken is the browser under it, so no switch of the engine asks for this.
//   bun run dev            (in another terminal)
//   bun run gone --origin http://localhost:5174           -> the main world
//   bun run gone --origin ... --path /alone               (a file seen alone)
//   bun run gone --origin ... --lost                      (the GPU taken away, no panic)
//   bun run gone --origin ... --lang pt-BR --out out/gone.png   (the page as it is left)
import { mkdirSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { openChrome } from './chrome';
import { freePort, ROOT } from './lib';

const args = process.argv.slice(2);
const option = (name: string, fallback: string) => {
	const at = args.indexOf(`--${name}`);
	return at >= 0 && args[at + 1] ? args[at + 1] : fallback;
};
const url = `${option('origin', 'http://localhost:5173')}${option('path', '/')}`;
const out = option('out', '');
const lang = option('lang', '');
const lost = args.includes('--lost');
/** The longest wait for the page to be drawn, and then for its words. */
const DRAWN_MS = 90_000;
const WORDS_MS = 5000;

/** What the page said since it was last asked: its console's errors and its exceptions. */
let heard: string[] = [];
const chrome = await openChrome({
	port: freePort(9360),
	flags: lang ? [`--lang=${lang}`, `--accept-lang=${lang}`] : [],
	hear(method, params) {
		if (method === 'Runtime.consoleAPICalled' && params.type === 'error') {
			heard.push(params.args.map((arg: any) => arg.value ?? arg.description ?? '').join(' '));
		} else if (method === 'Runtime.exceptionThrown') {
			const { text, exception } = params.exceptionDetails;
			heard.push(`${text} ${exception?.description ?? ''}`);
		}
	}
});
const { send } = chrome;

/** Runs in the page before anything else: keeps the sockets and the sound it opens, and counts the frames it asks for. */
function watch() {
	const kept = { sockets: [] as WebSocket[], sounds: [] as AudioContext[], frames: 0 };
	Object.assign(window, { kept });
	window.WebSocket = class extends WebSocket {
		constructor(...asked: ConstructorParameters<typeof WebSocket>) {
			super(...asked);
			// Vite's own socket asks for a protocol; the engine's does not.
			if (!asked[1]) kept.sockets.push(this);
		}
	};
	window.AudioContext = class extends AudioContext {
		constructor(options?: AudioContextOptions) {
			super(options);
			kept.sounds.push(this);
		}
	};
	const { getCurrentTexture } = GPUCanvasContext.prototype;
	GPUCanvasContext.prototype.getCurrentTexture = function () {
		kept.frames++;
		return getCurrentTexture.call(this);
	};
}

/** Runs in the page: how it stands. */
function look() {
	const { kept } = window as any;
	const dialogs = [...document.querySelectorAll<HTMLDialogElement>('dialog[open]')];
	return {
		frames: kept.frames as number,
		words: dialogs.map((dialog) => dialog.innerText.replace(/\s+/g, ' ').trim()),
		sockets: kept.sockets.filter((socket: WebSocket) => socket.readyState < WebSocket.CLOSING).length as number,
		sounds: kept.sounds.filter((sound: AudioContext) => sound.state !== 'closed').length as number,
		place: location.hash
	};
}

/** Runs in the page: the browser refuses the engine the view it draws its next frame on, which the engine takes as a panic, inside the frame. */
function refuse() {
	GPUTexture.prototype.createView = () => {
		throw new Error('refused by scripts/gone.ts');
	};
}

/** Runs in the page: a person who goes on, at the keys, the mouse and the window. */
async function goOn() {
	const canvas = document.querySelector('canvas');
	for (let turn = 0; turn < 60; turn++) {
		for (const kind of ['keydown', 'keyup']) window.dispatchEvent(new KeyboardEvent(kind, { code: 'KeyW', bubbles: true }));
		for (const kind of ['pointermove', 'pointerdown', 'pointerup']) canvas?.dispatchEvent(new PointerEvent(kind, { bubbles: true, pointerType: 'mouse' }));
		canvas?.dispatchEvent(new WheelEvent('wheel', { deltaY: 1, cancelable: true }));
		for (const kind of ['blur', 'focus']) window.dispatchEvent(new Event(kind));
		document.dispatchEvent(new Event('visibilitychange'));
		await new Promise((next) => setTimeout(next, 25));
	}
}

const run = async <T>(ask: () => T): Promise<Awaited<T>> => {
	const { result } = await send('Runtime.evaluate', { expression: `(${ask})()`, awaitPromise: true, returnByValue: true });
	return result?.value;
};
/** Looks until `done`, or for `ms`. */
async function until(done: (page: ReturnType<typeof look>) => boolean, ms: number) {
	const end = performance.now() + ms;
	for (;;) {
		const page = await run(look);
		if ((page && done(page)) || performance.now() > end) return page;
		await Bun.sleep(100);
	}
}

const wrong: string[] = [];
const hold = (true_: boolean, otherwise: string) => {
	if (!true_) wrong.push(otherwise);
};

await send('Runtime.enable');
await send('Page.enable');
await send('Page.addScriptToEvaluateOnNewDocument', { source: `(${watch})()` });
await send('Page.navigate', { url });
const drawn = await until(({ frames, words }) => frames > 120 && words.length === 0, DRAWN_MS);
if (!drawn || drawn.frames <= 120) throw new Error(`${url} drew no world: ${JSON.stringify(drawn)} ${heard.join('\n')}`);
// A click has the browser let sound out; Escape gives the pointer back.
for (const type of ['mousePressed', 'mouseReleased']) await send('Input.dispatchMouseEvent', { type, x: 640, y: 420, button: 'left', clickCount: 1 });
await Bun.sleep(3000);
const before = await run(look);
heard = [];

if (lost) await chrome.browser('Browser.crashGpuProcess');
else await run(refuse);
const told = await until(({ words }) => words.length > 0, WORDS_MS);
await Bun.sleep(500);
const first = heard;
heard = [];
await run(goOn);
const after = await run(look);

console.log(`${url}${lost ? ', the GPU taken away' : ', a panic'}`);
console.log(`before: ${JSON.stringify(before)}`);
console.log(`after:  ${JSON.stringify(after)}`);
console.log(`said as it stopped (${first.length}):\n${first.map((line) => `  ${line.trim().split('\n').slice(0, 3).join('\n  ')}`).join('\n')}`);
console.log(`said while a person went on: ${heard.length}${heard.length ? `, the first: ${heard[0].split('\n')[0]}` : ''}`);

hold(told.words.length === 1 && after.words.length === 1, `the words are to be shown once: ${JSON.stringify(after.words)}`);
const causes = first.filter((line) => (lost ? /GPU .*lost/ : /panicked at/).test(line));
hold(causes.length === 1, `the console is to keep one cause, and holds ${causes.length}`);
// The browser says a panic too, as the trap the engine ends in.
const others = first.filter((line) => !causes.includes(line) && !/unreachable/.test(line));
hold(others.length === 0 && first.length - causes.length <= 1, `more was said as it stopped:\n${others.join('\n')}`);
hold(heard.length === 0, `${heard.length} errors came after`);
hold(after.sockets === 0, 'the link to the world stands open');
hold(after.sounds === 0, 'the sound still plays');
hold(after.place === before.place, `the address left the place: ${before.place} -> ${after.place}`);

if (out) {
	const file = resolve(ROOT, out);
	mkdirSync(dirname(file), { recursive: true });
	const shot = await send('Page.captureScreenshot', { format: 'png' });
	await Bun.write(file, Buffer.from(shot.data, 'base64'));
	console.log(`-> ${file}`);
}
chrome.close();
for (const line of wrong) console.error(`WRONG: ${line}`);
if (wrong.length === 0) console.log('the engine stopped, and the page said so once');
process.exit(wrong.length ? 1 : 0);

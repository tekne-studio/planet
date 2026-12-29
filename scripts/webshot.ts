// What the browser build shows and says: opens a page of the running dev
// server in headless Chrome (WebGPU on, unless --webgl), prints its console and saves a PNG.
// The desktop shot cannot see a browser only failure; this can.
//   bun run dev            (in another terminal)
//   bun run webshot        -> out/web.png, from the main world
//   bun run webshot --path "/#4-K7M42Q" --wait 20 --out out/web.png
//   bun run webshot --eval "document.querySelector('.toggle button').click()"
//   bun run webshot --port 9334   (a second Chrome beside the first: two people in one world)
//   bun run webshot --eval "..." --after 6   (seconds between the script and the picture)
//   bun run webshot --eval "..." --film 2   (every frame painted for two seconds after the script: out/web-000.png on, their times in out/web.txt)
//   bun run webshot --lang pt-BR   (the page in the language a browser of that locale asks for)
//   bun run webshot --profile out/ada   (a browser kept between runs: what a page kept is there on the next)
//   bun run webshot --webgl   (a browser without WebGPU: the engine on its WebGL2 floor)
//   bun run webshot --touch   (a phone held sideways: fingers, no mouse, its size)
//   bun run webshot --drive walk.txt   (steps played as a person does, the picture after them: scripts/drive.ts has what a step may be)
//   bun run webshot --drive found.txt,walk.txt   (one after the other)
//   bun run webshot --drive walk.txt --mp4 out/walk.mp4   (a film of them, with the time on it)
//   bun run webshot --drive walk.txt --enter 'mundos agent enter box trial'   (opens the address this command prints, a secret, and asks it anew at each `enter`)
//   bun run webshot --drive walk.txt --file house.build   (what a `file` step gives the page)
//   bun run webshot --flora out/flora   (what plants cost the browser's frame, where `bun run shot --flora` stood: scripts/flora.ts)
//   bun run webshot --flora out/flora --software   (the same on SwiftShader, the CPU standing in for a GPU)
import { mkdirSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { openChrome, said } from './chrome';
import { driver, steps } from './drive';
import { BAR, caption, openFilm } from './film';
import { flora } from './flora';
import { ROOT } from './lib';

const args = process.argv.slice(2);
const option = (name: string, fallback: string) => {
	const at = args.indexOf(`--${name}`);
	return at >= 0 && args[at + 1] ? args[at + 1] : fallback;
};
const floraDir = args.includes('--flora') ? resolve(ROOT, option('flora', 'out/flora')) : '';
// The measure runs an engine of its own, on a page that runs none.
const plain = `${option('origin', 'http://[::1]:5173')}${option('path', floraDir ? '/ds' : '/')}`;
const enter = option('enter', '');
/** What lets somebody in, of each address a command gave: nothing printed here has any of it. */
const hidden: string[] = [];
const print = (line: string) => console.log(hidden.reduce((shown, part) => shown.replaceAll(part, '…'), line));
/** The address to open: `--enter`'s command says it by itself on stdout, so it is in no argument. */
async function address(): Promise<string> {
	if (!enter) return plain;
	const asked = Bun.spawn(['sh', '-c', enter], { stdout: 'pipe', stderr: 'inherit' });
	const said = (await new Response(asked.stdout).text()).trim();
	if ((await asked.exited) !== 0 || !URL.canParse(said)) throw new Error('--enter gave no address');
	hidden.push(...new URL(said).hash.split(/[#&=]/).filter((part) => part.length > 20));
	return said;
}
const script = option('drive', '');
const lines = script ? steps((await Promise.all(script.split(',').map((one) => Bun.file(resolve(one)).text()))).join('\n')) : [];
const mp4 = option('mp4', '');
if (mp4 && !script) throw new Error('--mp4 films the steps of --drive.');
const reel = mp4 ? openFilm(resolve(ROOT, mp4)) : null;
if (enter && !script) throw new Error('--enter opens the page for the steps of --drive.');
const file = option('file', '') && resolve(option('file', ''));
const out = resolve(ROOT, option('out', 'out/web.png'));
const waitMs = Number(option('wait', '15')) * 1000;
// Run in the page once it has settled, before the picture: a click, a walk.
const code = option('eval', '');
const afterMs = Number(option('after', '1')) * 1000;
// A motion is a film: every frame the page paints after the script, each
// named by its order and said with its time since the script.
const filmMs = Number(option('film', '0')) * 1000;
const PORT = Number(option('port', '9333'));
const lang = option('lang', '');
const webgl = args.includes('--webgl');
const software = args.includes('--software');
const touch = args.includes('--touch');
// A fresh browser each run, unless one is named to keep.
const profile = args.includes('--profile') ? resolve(ROOT, option('profile', '')) : undefined;

/** The pages framed from other sites, each a target of its own: its session, by the frame it fills. */
const frames = new Map<string, string>();
/** The addresses that answered since the page was entered, with no error: a film is played as it comes, and never comes whole. */
const came = new Set<string>();
/** The input whose chooser opened last. */
let chooser: number | null = null;
const chrome = await openChrome({
	port: PORT,
	profile,
	flags: [
		// The GPU's timestamps whole: Chrome rounds them to a tenth of a
		// millisecond otherwise.
		...(floraDir ? ['--enable-webgpu-developer-features'] : []),
		// WebGPU on SwiftShader: a GPU the CPU stands in for.
		...(software ? ['--use-webgpu-adapter=swiftshader', '--enable-unsafe-swiftshader', '--enable-features=Vulkan'] : []),
		...(lang ? [`--lang=${lang}`, `--accept-lang=${lang}`] : [])
	],
	hear: (method, params) => {
		if (method === 'Page.screencastFrame') film(params);
		else if (method === 'Target.attachedToTarget') {
			if (params.targetInfo.type === 'iframe') frames.set(params.targetInfo.targetId, params.sessionId);
		}
		else if (method === 'Target.detachedFromTarget') for (const [of, held] of frames) held === params.sessionId && frames.delete(of);
		else if (method === 'Page.fileChooserOpened') chooser = params.backendNodeId;
		else if (method === 'Network.responseReceived') {
			if (params.response.status < 400) came.add(params.response.url);
		} else if (method === 'Page.javascriptDialogOpening') {
			// A page that asks before it is left still owes something, and nobody is here to answer.
			print(`[${params.type}] the page asks: ${params.message || 'leave?'}`);
			void send('Page.handleJavaScriptDialog', { accept: false });
		} else said(method, params, print);
	}
});
const { send } = chrome;

/** When the page was asked for, by the clock its frames are timed on. */
let opened = 0;
let filming = 0;
const times: string[] = [];
function film(params: { data: string; sessionId: number; metadata: { timestamp?: number } }) {
	void send('Page.screencastFrameAck', { sessionId: params.sessionId });
	if (reel && opened) return reel.take(params.data, (params.metadata.timestamp ?? Date.now() / 1000) - opened);
	if (!filming) return;
	const frame = out.replace(/\.png$/, `-${String(times.length).padStart(3, '0')}.png`);
	mkdirSync(dirname(frame), { recursive: true });
	Bun.write(frame, Buffer.from(params.data, 'base64'));
	times.push(`${frame}\t${((performance.now() - filming) / 1000).toFixed(2)} s`);
}

await send('Runtime.enable');
await send('Log.enable');
await send('Page.enable');
// The page sees no `navigator.gpu`, as in a browser that has no WebGPU.
if (webgl) await send('Page.addScriptToEvaluateOnNewDocument', { source: 'delete Navigator.prototype.gpu;' });
// A phone: it takes fingers, its pointer is coarse and cannot hover.
if (touch) {
	await send('Emulation.setTouchEmulationEnabled', { enabled: true, maxTouchPoints: 5 });
	await send('Emulation.setEmulatedMedia', {
		features: [
			{ name: 'pointer', value: 'coarse' },
			{ name: 'hover', value: 'none' }
		]
	});
	await send('Emulation.setDeviceMetricsOverride', { width: 844, height: 390, deviceScaleFactor: 2, mobile: true });
}
/** A picture of the page as it stands. */
async function picture(file: string) {
	const shot = await send('Page.captureScreenshot', { format: 'png' });
	mkdirSync(dirname(file), { recursive: true });
	await Bun.write(file, Buffer.from(shot.data, 'base64'));
	print(`${enter ? 'the page' : plain} -> ${file}`);
}
/** Each caption as a picture, set on a page of its own, so the one filmed never has it. */
async function set(captions: { text: string; at: number }[], width: number) {
	const { targetId } = await send('Target.createTarget', { url: 'about:blank' });
	const { sessionId } = await send('Target.attachToTarget', { targetId, flatten: true });
	await send('Emulation.setDeviceMetricsOverride', { width, height: BAR, deviceScaleFactor: 1, mobile: false }, sessionId);
	const { frameTree } = await send('Page.getFrameTree', {}, sessionId);
	const pictures: { png: string; at: number }[] = [];
	for (const { text, at } of [{ text: '', at: 0 }, ...captions]) {
		await send('Page.setDocumentContent', { frameId: frameTree.frame.id, html: caption(text) }, sessionId);
		pictures.push({ png: (await send('Page.captureScreenshot', { format: 'png' }, sessionId)).data, at });
	}
	await send('Target.closeTarget', { targetId });
	return pictures;
}
let failed = false;
if (script) {
	const kept = lines.flatMap(({ step }) => (step.does === 'keep' ? [[`planet.${step.name}`, step.value]] : []));
	// Of the world's page alone: a frame of another site has its own.
	const source = `if (window === top && origin !== 'null') for (const [name, value] of ${JSON.stringify(kept)}) localStorage.setItem(name, value);`;
	if (kept.length) await send('Page.addScriptToEvaluateOnNewDocument', { source });
	// Only a page in front is let take the mouse, which is how the view is turned.
	await send('Page.bringToFront');
	await send('Target.setAutoAttach', { autoAttach: true, waitForDebuggerOnStart: false, flatten: true });
	await send('Network.enable');
	// A film has the shape of a screen, whatever a headless window gives its page.
	const size = touch ? { width: 844, height: 390 } : { width: 1280, height: 800 };
	if (!touch) await send('Emulation.setDeviceMetricsOverride', { ...size, deviceScaleFactor: 1, mobile: false });
	/** Opens the page from nothing, as one who comes in: an address that differs by its fragment alone would only move it. */
	async function open() {
		const left = await send('Page.navigate', { url: 'about:blank' });
		if (left.errorText) throw new Error('the page was not left: it asks to stay');
		await send('Network.clearBrowserCache');
		came.clear();
		const { errorText } = await send('Page.navigate', { url: await address() });
		if (errorText) throw new Error(`the page did not open: ${errorText}`);
	}
	const seconds = () => Date.now() / 1000 - opened;
	const captions: { text: string; at: number }[] = [];
	const play = driver(chrome, {
		frames,
		size,
		lang: lang || 'en',
		file,
		shot: (name) => picture(out.replace(/\.png$/, `-${name}.png`)),
		say: (text) => {
			captions.push({ text, at: seconds() });
			if (text) print(`          ${text}`);
		},
		enter: open,
		answered: (part) => [...came].filter((url) => url.includes(part)).length,
		chooser: () => {
			const input = chooser;
			chooser = null;
			return input;
		}
	});
	opened = Date.now() / 1000;
	// Every other frame: thirty a second, as the film has.
	if (reel) await send('Page.startScreencast', { format: 'jpeg', quality: 90, everyNthFrame: 2 });
	try {
		await open();
		for (const { said, step } of lines) {
			print(`${seconds().toFixed(1).padStart(6)} s  ${said}`);
			await play(step);
		}
	} catch (error) {
		failed = true;
		print(`✗ ${(error as Error).message}`);
	}
	if (reel) {
		// The last thing done is seen for a moment.
		await Bun.sleep(500);
		await send('Page.stopScreencast');
		mkdirSync(dirname(resolve(ROOT, mp4)), { recursive: true });
		const end = seconds();
		print(`${await reel.write(end, await set(captions, size.width))} frames, ${end.toFixed(1)} s -> ${resolve(ROOT, mp4)}`);
	}
} else {
	await send('Page.navigate', { url: plain });
	await Bun.sleep(waitMs);
}
if (floraDir) {
	await flora(send, floraDir, software);
	chrome.close();
	process.exit(0);
}
if (filmMs > 0) {
	await send('Page.startScreencast', { format: 'png' });
	filming = performance.now();
	if (code) await send('Runtime.evaluate', { expression: code });
	await Bun.sleep(filmMs);
	await send('Page.stopScreencast');
	filming = 0;
	const index = out.replace(/\.png$/, '.txt');
	await Bun.write(index, `${times.join('\n')}\n`);
	console.log(`${times.length} frames -> ${index}`);
} else if (code) {
	await send('Runtime.evaluate', { expression: code });
	await Bun.sleep(afterMs);
}
await picture(out);
// A kept browser is closed as a person closes it, so what the page kept is
// written down before it goes; a signal loses it.
if (args.includes('--profile')) await chrome.leave();
chrome.close();
process.exit(failed ? 1 : 0);

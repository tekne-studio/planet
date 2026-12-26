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
//   bun run webshot --flora out/flora   (what plants cost the browser's frame, where `bun run shot --flora` stood: scripts/flora.ts)
//   bun run webshot --flora out/flora --software   (the same on SwiftShader, the CPU standing in for a GPU)
import { mkdirSync, mkdtempSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { dirname, join, resolve } from 'node:path';
import { openChrome, said } from './chrome';
import { flora } from './flora';
import { ROOT } from './lib';

const args = process.argv.slice(2);
const option = (name: string, fallback: string) => {
	const at = args.indexOf(`--${name}`);
	return at >= 0 && args[at + 1] ? args[at + 1] : fallback;
};
const floraDir = args.includes('--flora') ? resolve(ROOT, option('flora', 'out/flora')) : '';
// The measure runs an engine of its own, on a page that runs none.
const url = `${option('origin', 'http://[::1]:5173')}${option('path', floraDir ? '/ds' : '/')}`;
const out = resolve(ROOT, option('out', 'out/web.png'));
const waitMs = Number(option('wait', '15')) * 1000;
// Run in the page once it has settled, before the picture: a click, a walk.
const script = option('eval', '');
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
const profile = args.includes('--profile') ? resolve(ROOT, option('profile', '')) : mkdtempSync(join(tmpdir(), 'planet-webshot-'));
mkdirSync(profile, { recursive: true });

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
	hear: (method, params) => (method === 'Page.screencastFrame' ? film(params) : said(method, params))
});
const { send } = chrome;

let filming = 0;
const times: string[] = [];
function film(params: { data: string; sessionId: number }) {
	void send('Page.screencastFrameAck', { sessionId: params.sessionId });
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
await send('Page.navigate', { url });
await Bun.sleep(waitMs);
if (floraDir) {
	await flora(send, floraDir, software);
	chrome.close();
	process.exit(0);
}
if (filmMs > 0) {
	await send('Page.startScreencast', { format: 'png' });
	filming = performance.now();
	if (script) await send('Runtime.evaluate', { expression: script });
	await Bun.sleep(filmMs);
	await send('Page.stopScreencast');
	filming = 0;
	const index = out.replace(/\.png$/, '.txt');
	await Bun.write(index, `${times.join('\n')}\n`);
	console.log(`${times.length} frames -> ${index}`);
} else if (script) {
	await send('Runtime.evaluate', { expression: script });
	await Bun.sleep(afterMs);
}
const shot = await send('Page.captureScreenshot', { format: 'png' });
mkdirSync(dirname(out), { recursive: true });
await Bun.write(out, Buffer.from(shot.data, 'base64'));
console.log(`${url} -> ${out}`);
// A kept browser is closed as a person closes it, so what the page kept is
// written down before it goes; a signal loses it.
if (args.includes('--profile')) await chrome.leave();
chrome.close();
process.exit(0);

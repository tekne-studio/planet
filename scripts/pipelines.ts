// How long the graphics driver takes to make each pipeline of the browser
// build the first time it ever sees it, against ceilings. Fails when one is
// passed: a pipeline a page waits for is a page that stands still.
//   bun run wasm           (the build it times)
//   bun run pipelines
//   bun run pipelines --port 9335   (beside another Chrome)
// A driver keeps what it once compiled, so a second visit costs nothing and
// hides the first one's wait. Each pipeline is made again here with the
// numbers in its shaders moved a hair, by a turn drawn for the run. A turn an
// earlier run drew is in the driver's cache and measures nothing: that run
// fails, and says so.
// The ceilings are for the development machine (Apple silicon); a phone takes
// several times as long. It wants the machine to itself, as `bench` does.
import { openChrome, said } from './chrome';
import { freePort, HOST, ROOT } from './lib';

/** One pipeline alone. The dearest a plain world has takes half of this. */
const CEILING_MS = 500;
/**
 * All of them, one after the other. A plain world's 40 take 5.7 to 5.9 s, a
 * second of it for the shade under the crowns, which every lit shader reads.
 * What is made once the world stands is not among them.
 */
const WHOLE_CEILING_MS = 6500;
/**
 * Under this a pipeline, on average, the driver compiled nothing: one it
 * holds takes 3 ms, and one it makes 115.
 */
const COLD_MS = 15;
/**
 * The turns a run draws from. Whole ones: a fraction of a turn rounds to the
 * same number in some shaders. The last moves a number by a hundredth.
 */
const TURNS = 10_000;
/** A pipeline over its ceiling is made this many times in all and its best counts: a busy machine only adds. */
const TRIES = 3;
/** Where the eye stands: the shore of a plain world, its land, sea and plants in view. */
const PLACE = '1-YR54ARR@-1,274,14';
/** Past this the run ends, and says where it was. */
const LIMIT_MS = 180_000;

/** `source` with its numbers moved by `turn` millionths: a program of the same shape, another each turn. */
export function altered(source: string, turn: number): string {
	const move = (whole: boolean) =>
		source.replace(/(?<![\w.])\d+\.\d+(?![\w.])/g, (text) => {
			const value = Number(text);
			if (value === 0 || Number.isInteger(value) !== whole) return text;
			return (value * (1 + turn * 1e-6)).toFixed(12);
		});
	// Whole numbers are what a compiler folds away: they are moved only in a
	// shader that has no other.
	const fractions = move(false);
	return fractions === source ? move(true) : fractions;
}

/** One pipeline: what it is called, its best time, its program's length, and what went wrong. */
interface Row {
	label: string;
	ms: number;
	chars: number;
	error?: string;
}

/** What a run says of its pipelines, dearest first, and whether all of it holds. */
export function judged(rows: Row[]): { held: boolean; lines: string[] } {
	const whole = rows.reduce((sum, { ms }) => sum + ms, 0);
	if (whole < COLD_MS * rows.length && !rows.some(({ error }) => error))
		return {
			held: false,
			lines: [
				`FAIL nothing was measured: all ${rows.length} took ${whole.toFixed(0)} ms, so the driver held them from an earlier run. Run it again.`
			]
		};
	let held = whole <= WHOLE_CEILING_MS;
	const lines = rows
		.toSorted((a, b) => b.ms - a.ms)
		.map(({ label, ms, chars, error }) => {
			const over = ms > CEILING_MS;
			held &&= !over && !error;
			return `${error ? 'FAIL' : over ? 'OVER' : 'ok  '} ${label}: ${ms.toFixed(0)} ms, ${(chars / 1000).toFixed(0)} thousand characters${error ? `: ${error}` : ''}`;
		});
	lines.push(
		`${whole > WHOLE_CEILING_MS ? 'OVER' : 'ok  '} all ${rows.length}, one after the other: ${whole.toFixed(0)} ms (ceilings: ${CEILING_MS} each, ${WHOLE_CEILING_MS} for all)`
	);
	return { held, lines };
}

/** Runs in the page before anything else: keeps each pipeline the engine makes, and its shaders. */
function watch() {
	const kept = { made: [] as object[], source: new Map() };
	Object.assign(window, { kept });
	const device = (window as any).GPUDevice.prototype;
	const shader = device.createShaderModule;
	device.createShaderModule = function (asked: any) {
		const module = shader.call(this, asked);
		kept.source.set(module, asked.code);
		return module;
	};
	for (const name of ['createRenderPipeline', 'createComputePipeline', 'createRenderPipelineAsync', 'createComputePipelineAsync']) {
		const make = device[name];
		device[name] = function (asked: object) {
			kept.made.push({ device: this, asked, make: `${name.replace('Async', '')}Async` });
			return make.call(this, asked);
		};
	}
}

/** Runs in the page: an engine alone, brought to a settled world, then each of its pipelines made cold. */
async function inPage(ceiling: number, tries: number, turn: number, place: string) {
	const page = window as any;
	const engineModule = await import('/pkg/shell_web.js' as string);
	await engineModule.default();
	const canvas = document.createElement('canvas');
	canvas.style.cssText = 'position:fixed;inset:0;width:100%;height:100%';
	document.body.replaceChildren(canvas);
	let settled = false;
	const engine = await engineModule.Engine.create(canvas, (json: string) => {
		if (JSON.parse(json).type === 'settled') settled = true;
	}, '{}');
	// No world is linked to say what is on: every plugin.
	engine.rehearse();
	engine.command(JSON.stringify({ type: 'go_to', place }));
	const nextFrame = page.requestAnimationFrame.bind(page);
	for (let frame = 0; !settled && frame < 1800; frame++) await new Promise(nextFrame);
	// The engine stops, so nothing is drawn beside what is timed.
	page.requestAnimationFrame = () => 0;
	const made = [...page.kept.made];
	if (made.length > 0) await made[0].device.queue.onSubmittedWorkDone();
	const rows: Row[] = [];
	for (const { device, asked, make } of made) {
		const label = asked.label || 'unnamed';
		const row: Row = { label, ms: Number.POSITIVE_INFINITY, chars: 0 };
		page.at = label;
		for (let attempt = 0; attempt < tries && row.ms > ceiling && !row.error; attempt++) {
			const fresh = new Map();
			const again = { ...asked };
			turn += 3;
			for (const stage of ['vertex', 'fragment', 'compute']) {
				if (!asked[stage]) continue;
				const { module } = asked[stage];
				if (!fresh.has(module)) {
					const source = page.kept.source.get(module);
					const code = altered(source, turn);
					if (code === source) row.error = 'its shader has no number to move, so its first time cannot be seen';
					fresh.set(module, device.createShaderModule({ code }));
				}
				again[stage] = { ...asked[stage], module: fresh.get(module) };
			}
			row.chars = [...fresh.keys()].reduce((sum, module) => sum + page.kept.source.get(module).length, 0);
			// Reading the shader is the browser's; what is timed is the driver's.
			for (const module of fresh.values()) await module.getCompilationInfo();
			const before = performance.now();
			await device[make](again).catch((error: Error) => (row.error = error.message));
			row.ms = Math.min(row.ms, performance.now() - before);
		}
		rows.push(row);
	}
	return { settled, rows };
}

async function run(port: number): Promise<boolean> {
	const turn = 1 + Math.floor(Math.random() * TURNS);
	const files: Record<string, string> = {
		'/pkg/': `${ROOT}/apps/web/src/lib/engine/pkg/`,
		'/assets/': `${ROOT}/assets/`
	};
	if (!(await Bun.file(`${files['/pkg/']}shell_web.js`).exists())) throw new Error('No browser build here: run `bun run wasm` first.');
	const server = Bun.serve({
		hostname: HOST,
		port: freePort(5273),
		async fetch(request) {
			const path = decodeURIComponent(new URL(request.url).pathname);
			if (path === '/') return new Response('<!doctype html><body></body>', { headers: { 'content-type': 'text/html' } });
			const root = Object.keys(files).find((prefix) => path.startsWith(prefix));
			const file = root && Bun.file(files[root] + path.slice(root.length));
			return file && (await file.exists()) ? new Response(file) : new Response(null, { status: 404 });
		}
	});
	const chrome = await openChrome({
		port,
		hear: (method, params) => {
			if (method === 'Runtime.exceptionThrown' || params?.type === 'error') said(method, params);
		}
	});
	try {
		await chrome.send('Runtime.enable');
		await chrome.send('Page.enable');
		await chrome.send('Page.addScriptToEvaluateOnNewDocument', { source: `(${watch})()` });
		await chrome.send('Page.navigate', { url: `http://${HOST}:${server.port}/` });
		await Bun.sleep(500);
		const answer = await Promise.race([
			chrome.send('Runtime.evaluate', {
				expression: `${altered}; (${inPage})(${CEILING_MS}, ${TRIES}, ${turn}, ${JSON.stringify(PLACE)})`,
				awaitPromise: true,
				returnByValue: true
			}),
			Bun.sleep(LIMIT_MS)
		]);
		if (!answer) {
			const at = await Promise.race([chrome.send('Runtime.evaluate', { expression: 'window.at' }), Bun.sleep(2000)]);
			throw new Error(`Not done in ${LIMIT_MS / 1000} s; it was at: ${at?.result?.value ?? 'the start of the world'}`);
		}
		if (answer.exceptionDetails || !answer.result?.value) {
			const { exceptionDetails: failed } = answer;
			throw new Error(`The page failed: ${failed?.exception?.description ?? failed?.text ?? JSON.stringify(answer)}`);
		}
		const { settled, rows } = answer.result.value as { settled: boolean; rows: Row[] };
		if (!settled) throw new Error('The world never settled, so its pipelines are not all made.');
		if (rows.length === 0) throw new Error('The engine made no pipeline: this Chrome gave it no WebGPU.');
		const { held, lines } = judged(rows);
		for (const line of lines) console.log(line);
		return held;
	} finally {
		await chrome.leave();
		chrome.close();
		server.stop(true);
	}
}

if (import.meta.main) {
	const at = process.argv.indexOf('--port');
	process.exit((await run(at > 0 ? Number(process.argv[at + 1]) : 9335)) ? 0 : 1);
}

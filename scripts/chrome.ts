// A headless Chrome, driven over its debugging protocol: what `webshot` looks
// through and `pipelines` times.
import { spawn } from 'node:child_process';
import { mkdirSync, mkdtempSync, rmSync } from 'node:fs';
import { createServer } from 'node:net';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

export interface Chrome {
	/**
	 * Asks the page, or a target attached to it by its `session`: a command that
	 * fails answers its error in place of a result.
	 */
	send(method: string, params?: object, session?: string): Promise<any>;
	/** Asks the browser itself, past its pages, and waits for no answer. */
	browser(method: string): Promise<void>;
	/** The process its pages draw through; null while there is none. */
	gpu(): number | null;
	/** Closes the browser as a person does, so what its pages kept is written down. */
	leave(): Promise<void>;
	/** Stops it at once. */
	close(): void;
}

/** Refuses a port something already answers on: a second browser there would run unheard. */
export async function claimPort(port: number): Promise<void> {
	const server = createServer();
	await new Promise<void>((free, taken) => {
		server.once('error', (error: NodeJS.ErrnoException) =>
			taken(error.code === 'EADDRINUSE' ? new Error(`Port ${port} is taken: stop what runs there, or name another with --port.`) : error)
		);
		server.listen({ port, host: '127.0.0.1', exclusive: true }, () => server.close(() => free()));
	});
}

/**
 * Ends the process `pid` when this one ends, however it does, and takes the
 * `folder` it wrote in with it: a signal that kills gives no time to clean
 * up, so a shell of its own session waits on a pipe only this process holds,
 * and the system closes it. What the process wrote last lands after its end,
 * so the folder is taken twice.
 */
export function leash(pid: number, folder?: string): void {
	const take = folder ? 'kill -9 "$1" 2>/dev/null; rm -rf "$2"; sleep 1; rm -rf "$2"' : 'kill "$1" 2>/dev/null';
	const keeper = spawn('/bin/sh', ['-c', `read -r _; ${take}`, 'sh', String(pid), folder ?? ''], {
		detached: true,
		stdio: ['pipe', 'ignore', 'ignore']
	});
	keeper.unref();
	(keeper.stdin as unknown as { unref?: () => void }).unref?.();
}

type Target = { type: string; webSocketDebuggerUrl: string };

/**
 * A browser on `port`, WebGPU on; `hear` is told each event of its page. Its
 * data is kept in `profile`, or in a fresh folder that goes with the run.
 */
export async function openChrome(asked: {
	port: number;
	profile?: string;
	flags?: string[];
	hear: (method: string, params: any) => void;
}): Promise<Chrome> {
	const { port, flags = [], hear } = asked;
	await claimPort(port);
	const profile = asked.profile ?? mkdtempSync(join(tmpdir(), 'planet-chrome-'));
	mkdirSync(profile, { recursive: true });
	const binary =
		process.env.CHROME ??
		Bun.which('google-chrome') ??
		Bun.which('chromium') ??
		'/Applications/Google Chrome.app/Contents/MacOS/Google Chrome';
	const chrome = Bun.spawn(
		[
			binary,
			'--headless=new',
			`--remote-debugging-port=${port}`,
			'--enable-unsafe-webgpu',
			...flags,
			`--user-data-dir=${profile}`,
			'--window-size=1280,720',
			'about:blank'
		],
		{ stdout: 'ignore', stderr: 'ignore' }
	);
	leash(chrome.pid, asked.profile ? undefined : profile);
	// A fresh browser's folder, some 70 MB, goes with the run however it ends.
	// Chrome's last writes land after its kill, so the removal is tried again.
	process.on('exit', () => {
		chrome.kill('SIGKILL');
		if (!asked.profile) rmSync(profile, { recursive: true, force: true, maxRetries: 20, retryDelay: 100 });
	});
	for (const signal of ['SIGINT', 'SIGTERM'] as const) process.on(signal, () => process.exit(1));
	let targets: Target[] = [];
	for (let attempt = 0; attempt < 40 && targets.length === 0; attempt++) {
		await Bun.sleep(250);
		targets = await fetch(`http://localhost:${port}/json`)
			.then((response) => response.json() as Promise<Target[]>)
			.catch(() => []);
	}
	const page = targets.find((target) => target.type === 'page');
	if (!page) {
		chrome.kill();
		throw new Error(`Chrome did not start (${binary}). Set CHROME to its path.`);
	}
	const socket = new WebSocket(page.webSocketDebuggerUrl);
	let sent = 0;
	const waiting = new Map<number, (result: any) => void>();
	socket.onmessage = (event) => {
		const { id, result, error, method, params } = JSON.parse(event.data as string);
		if (!id) return hear(method, params);
		waiting.get(id)?.(result ?? { error });
		waiting.delete(id);
	};
	await new Promise((open) => (socket.onopen = open));
	const browser = async (method: string) => {
		const version = await fetch(`http://localhost:${port}/json/version`).then((response) => response.json());
		const whole = new WebSocket((version as { webSocketDebuggerUrl: string }).webSocketDebuggerUrl);
		await new Promise((open) => (whole.onopen = open));
		whole.send(JSON.stringify({ id: 1, method }));
	};
	return {
		send: (method, params = {}, sessionId) =>
			new Promise((done) => {
				waiting.set(++sent, done);
				socket.send(JSON.stringify({ id: sent, method, params, sessionId }));
			}),
		browser,
		gpu() {
			const children = Bun.spawnSync(['pgrep', '-P', String(chrome.pid), '-f', 'type=gpu-process']).stdout.toString();
			return Number.parseInt(children) || null;
		},
		async leave() {
			await browser('Browser.close');
			await Promise.race([chrome.exited, Bun.sleep(5000)]);
		},
		close() {
			socket.close();
			chrome.kill();
		}
	};
}

/** Prints what a page says: its console, its exceptions and the browser's own log. */
export function said(method: string, params: any, print: (line: string) => void = console.log) {
	if (method === 'Runtime.consoleAPICalled') {
		const text = params.args.map((arg: any) => arg.value ?? arg.description ?? '').join(' ');
		print(`[${params.type}] ${text}`);
	} else if (method === 'Runtime.exceptionThrown') {
		print(`[exception] ${JSON.stringify(params.exceptionDetails)}`);
	} else if (method === 'Log.entryAdded') {
		print(`[${params.entry.level}] ${params.entry.text}`);
	}
}

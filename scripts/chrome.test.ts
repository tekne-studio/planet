import { expect, test } from 'bun:test';
import { chmodSync, existsSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { createServer, type AddressInfo } from 'node:net';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { claimPort } from './chrome';

const alive = (pid: number) => {
	try {
		process.kill(pid, 0);
		return true;
	} catch {
		return false;
	}
};

test('a taken port is an error that names it', async () => {
	const server = createServer();
	await new Promise<void>((open) => server.listen(0, '127.0.0.1', open));
	const { port } = server.address() as AddressInfo;
	await expect(claimPort(port)).rejects.toThrow(`Port ${port} is taken`);
	await new Promise((closed) => server.close(closed));
	await claimPort(port);
});

for (const signal of ['SIGTERM', 'SIGKILL'] as const) {
	test(`a run ended by ${signal} takes what it started with it`, async () => {
		const run = Bun.spawn(
			[
				process.execPath,
				'-e',
				`import { leash } from ${JSON.stringify(join(import.meta.dir, 'chrome.ts'))};
				const held = Bun.spawn(['sleep', '60']);
				leash(held.pid);
				console.log(held.pid);
				await Bun.sleep(60000);`
			],
			{ stdout: 'pipe' }
		);
		const { value } = await run.stdout.getReader().read();
		const held = Number(new TextDecoder().decode(value));
		expect(alive(held)).toBe(true);
		run.kill(signal);
		await run.exited;
		for (let wait = 0; wait < 40 && alive(held); wait++) await Bun.sleep(50);
		expect(alive(held)).toBe(false);
	});
}

// A stand-in for the browser, which says where its data goes, writes there and stays.
const STAND_IN = `#!/bin/sh
for arg in "$@"; do case "$arg" in --user-data-dir=*) folder="\${arg#*=}";; esac; done
echo kept > "$folder/data"
echo "$$ $folder" > "$SAID"
exec sleep 60
`;

for (const [end, kept] of [
	['its own end', false],
	['SIGTERM', false],
	['SIGKILL', false],
	['SIGKILL', true]
] as const) {
	test(`a run ended by ${end} ${kept ? 'leaves a folder it was given' : 'takes its fresh folder with it'}`, async () => {
		const here = mkdtempSync(join(tmpdir(), 'planet-test-'));
		const [browser, said, given] = ['browser', 'said', 'given'].map((name) => join(here, name));
		writeFileSync(browser, STAND_IN);
		chmodSync(browser, 0o755);
		const profile = kept ? `, profile: ${JSON.stringify(given)}` : '';
		const run = Bun.spawn(
			[
				process.execPath,
				'-e',
				`import { openChrome } from ${JSON.stringify(join(import.meta.dir, 'chrome.ts'))};
				${end === 'its own end' ? 'setTimeout(() => process.exit(0), 1000);' : ''}
				await openChrome({ port: ${await freed()}, hear() {}${profile} });`
			],
			{ env: { ...process.env, CHROME: browser, SAID: said }, stdout: 'ignore', stderr: 'ignore' }
		);
		for (let wait = 0; wait < 100 && !existsSync(said); wait++) await Bun.sleep(50);
		await Bun.sleep(50);
		const [pid, folder] = readFileSync(said, 'utf8').trim().split(' ');
		expect(existsSync(join(folder, 'data'))).toBe(true);
		if (end !== 'its own end') run.kill(end);
		await run.exited;
		for (let wait = 0; wait < 60 && (alive(Number(pid)) || (!kept && existsSync(folder))); wait++) await Bun.sleep(50);
		expect(alive(Number(pid))).toBe(false);
		expect(existsSync(folder)).toBe(kept);
		rmSync(here, { recursive: true, force: true });
	});
}

/** A port nothing holds. */
async function freed(): Promise<number> {
	const server = createServer();
	await new Promise<void>((open) => server.listen(0, '127.0.0.1', open));
	const { port } = server.address() as AddressInfo;
	await new Promise((closed) => server.close(closed));
	return port;
}

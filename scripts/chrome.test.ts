import { expect, test } from 'bun:test';
import { createServer, type AddressInfo } from 'node:net';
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

/**
 * A copy saved to a file: the engine writes its head, and the files its
 * parts show are read from the world and follow it, byte for byte, so the
 * file opens with no world alive. They are joined as blobs, never held by
 * the engine.
 */
import { Refused } from '$lib/instance';
import type { Seam } from '$lib/plugins/plugin';
import { parseRefused, parseWritten, type Copied } from './protocol';

/** The name a saved build is given: the day it was saved. */
export const nameOf = (day: Date): string => `build-${day.toISOString().slice(0, 10)}.build`;

/** The head the engine writes for what was copied, its files that long. Throws a `Refused` with why it wrote none. */
function headOf(seam: Seam, lengths: number[]): Promise<Uint8Array<ArrayBuffer>> {
	return new Promise((written, failed) => {
		const stop = seam.listen((kind, event) => {
			const head = kind === 'written' ? parseWritten(event) : null;
			const refused = kind === 'refused' ? parseRefused(event) : null;
			if (!head && !refused) return;
			stop();
			if (head) written(head);
			else failed(new Refused(refused ?? 'nothing'));
		});
		seam.command('write', { lengths });
	});
}

/** The whole file of what was copied. Throws a `Refused`: `unreachable` when the world did not give a file it shows. */
export async function buildFile(seam: Seam, copied: Copied): Promise<Blob> {
	const files = await Promise.all(copied.files.map((name) => seam.read(`asset://${name}`)));
	const head = await headOf(
		seam,
		files.map((file) => file.size)
	);
	return new Blob([head, ...files], { type: 'application/octet-stream' });
}

/** Gives a file to the person, the browser's download. */
export function download(file: Blob, name: string): void {
	const link = document.createElement('a');
	link.href = URL.createObjectURL(file);
	link.download = name;
	link.click();
	setTimeout(() => URL.revokeObjectURL(link.href), 0);
}

// A film of what a page painted, each frame for as long as it stood, with the
// time since the start under it: a wait is read off the film and never guessed.
import { mkdtempSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';

/** The clock's digits, five dots by seven, a number to a row: no font is asked of the machine. */
const GLYPHS: Record<string, number[]> = {
	0: [14, 17, 19, 21, 25, 17, 14],
	1: [4, 12, 4, 4, 4, 4, 14],
	2: [14, 17, 1, 2, 4, 8, 31],
	3: [31, 2, 4, 2, 1, 17, 14],
	4: [2, 6, 10, 18, 31, 2, 2],
	5: [31, 16, 30, 1, 1, 17, 14],
	6: [6, 8, 16, 30, 17, 17, 14],
	7: [31, 1, 2, 4, 8, 8, 8],
	8: [14, 17, 17, 14, 17, 17, 14],
	9: [14, 17, 17, 15, 1, 2, 12],
	'.': [0, 0, 0, 0, 0, 12, 12],
	s: [0, 0, 14, 16, 14, 1, 30],
	' ': [0, 0, 0, 0, 0, 0, 0]
};
const DOT = 3;
const LETTERS = 8;
export const CLOCK = { width: (LETTERS * 6 + 3) * DOT, height: 11 * DOT, rate: 10 };

/** The clock at a tenth of a second, as pixels: white on black, seen over any page. */
export function clock(tenths: number): Uint8Array<ArrayBuffer> {
	const { width, height } = CLOCK;
	const said = `${(tenths / 10).toFixed(1)} s`.padStart(LETTERS);
	const pixels = new Uint8Array(width * height * 4);
	for (let y = 0; y < height; y++) {
		for (let x = 0; x < width; x++) {
			const [column, row] = [Math.floor(x / DOT) - 2, Math.floor(y / DOT) - 2];
			const lit =
				column >= 0 && column % 6 < 5 && ((GLYPHS[said[Math.floor(column / 6)] ?? ' ']?.[row] ?? 0) >> (4 - (column % 6))) & 1;
			pixels.set(lit ? [255, 255, 255, 255] : [0, 0, 0, 190], (y * width + x) * 4);
		}
	}
	return pixels;
}

/** What `ffmpeg` is told to show: each frame until the next, and the last until the end. */
export function reel(frames: { file: string; at: number }[], end: number): string {
	const lines = frames.flatMap(({ file, at }, i) => {
		const from = i === 0 ? 0 : at;
		const next = frames[i + 1]?.at ?? end;
		return [`file '${file}'`, `duration ${Math.max(0.001, next - from).toFixed(3)}`];
	});
	// the last is named twice, or its own time is not kept
	return ['ffconcat version 1.0', ...lines, `file '${frames.at(-1)!.file}'`, ''].join('\n');
}

/** How tall the bar under the page is, where the film says what is going on. */
export const BAR = 56;

/** What a caption is set in, as a page of the browser's own that is only as big as the bar. */
export const caption = (text: string) =>
	`<!doctype html><meta charset="utf-8"><body style="margin:0;height:${BAR}px;background:#000;color:#fff;font:22px/${BAR}px system-ui,sans-serif;text-align:center;white-space:nowrap">${text.replace(/&/g, '&amp;').replace(/</g, '&lt;')}`;

/** Takes frames as the page paints them, and writes them as one film. Refuses to start where nothing can write it. */
export function openFilm(out: string) {
	const ffmpeg = Bun.which('ffmpeg');
	if (!ffmpeg) throw new Error('A film takes ffmpeg, which is not here.');
	const folder = mkdtempSync(join(tmpdir(), 'planet-film-'));
	process.on('exit', () => rmSync(folder, { recursive: true, force: true }));
	const frames: { file: string; at: number }[] = [];
	const written: Promise<unknown>[] = [];
	return {
		/** A frame, painted `at` seconds from the start. */
		take(jpeg: string, at: number) {
			const file = join(folder, `${String(frames.length).padStart(6, '0')}.jpg`);
			frames.push({ file, at: Math.max(0, at) });
			written.push(Bun.write(file, Buffer.from(jpeg, 'base64')));
		},
		/** Writes the film, `end` seconds long, with each caption, a picture as wide as the page, from its time on. */
		async write(end: number, captions: { png: string; at: number }[]): Promise<number> {
			if (!frames.length) throw new Error('The page painted nothing to film.');
			await Promise.all(written);
			const list = join(folder, 'reel.txt');
			await Bun.write(list, reel(frames, end));
			const bars = captions.map(({ png, at }, i) => ({ png, at, file: join(folder, `caption-${i}.png`) }));
			await Promise.all(bars.map(({ file, png }) => Bun.write(file, Buffer.from(png, 'base64'))));
			const bar = join(folder, 'captions.txt');
			await Bun.write(bar, reel(bars, end));
			// an even size, which the codec asks for; the clock stands in the bar, over nothing of the page
			const page = '[0:v]fps=30,crop=trunc(iw/2)*2:trunc(ih/2)*2';
			const under = `${page},pad=iw:ih+${BAR}[tall];[2:v]fps=30[bar];[tall][bar]overlay=0:H-h[page]`;
			const { width, height, rate } = CLOCK;
			const clocks = Array.from({ length: Math.ceil(end * rate) }, (_, tenth) => clock(tenth));
			const run = Bun.spawn(
				[
					...[ffmpeg, '-v', 'error', '-y', '-f', 'concat', '-safe', '0', '-i', list],
					...['-f', 'rawvideo', '-pix_fmt', 'rgba', '-s', `${width}x${height}`, '-r', String(rate), '-i', 'pipe:0'],
					...['-f', 'concat', '-safe', '0', '-i', bar],
					...['-filter_complex', `${under};[page][1:v]overlay=12:H-(${BAR}+h)/2`],
					...['-t', end.toFixed(3), '-c:v', 'libx264', '-crf', '20', '-pix_fmt', 'yuv420p', '-movflags', '+faststart', out]
				],
				{ stdin: new Blob(clocks), stdout: 'ignore', stderr: 'pipe' }
			);
			const why = await new Response(run.stderr).text();
			if ((await run.exited) !== 0) throw new Error(`ffmpeg: ${why.trim()}`);
			return frames.length;
		}
	};
}

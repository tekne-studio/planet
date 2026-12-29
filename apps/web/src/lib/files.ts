/**
 * The world's files: a heavy file sent to the world, which names it by its
 * content, and read back by that name. The
 * routes are `server/internal/api/upload.go`.
 */
import { Refused } from './instance';

/** What a kept file is called in a record: `asset://<sha256>.<ext>`. */
export type Asset = `asset://${string}`;

/** The kinds the world takes, each read off the first bytes and never off a name. */
export type Kind = 'vox' | 'glb' | 'png' | 'jpg' | 'webp' | 'gif' | 'mp4' | 'mp3' | 'm4a' | 'ogg' | 'wasm';

/** The kind of some bytes, as the server reads it. Null for bytes of no kind the world takes. */
export function kindOf(head: Uint8Array): Kind | null {
	const starts = (bytes: number[], at = 0) => bytes.every((byte, i) => head[at + i] === byte);
	const ascii = (text: string, at = 0) => starts([...text].map((c) => c.charCodeAt(0)), at);
	if (ascii('VOX ')) return 'vox';
	// A binary glTF opens with `glTF` and its version, a little endian 2.
	if (ascii('glTF') && starts([2, 0, 0, 0], 4)) return 'glb';
	if (starts([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a])) return 'png';
	if (starts([0xff, 0xd8, 0xff])) return 'jpg';
	if (head.length >= 12 && ascii('RIFF') && ascii('WEBP', 8)) return 'webp';
	if (ascii('GIF87a') || ascii('GIF89a')) return 'gif';
	// An MP4 and an M4A open with a box whose type is `ftyp`, after its four byte size; the brand after says which.
	if (head.length >= 12 && ascii('ftyp', 4) && ascii('M4A ', 8)) return 'm4a';
	if (head.length >= 8 && ascii('ftyp', 4)) return 'mp4';
	// An MP3 opens with an ID3 tag, or straight with a frame's sync bits.
	if (ascii('ID3') || (head.length >= 2 && head[0] === 0xff && (head[1] & 0xe0) === 0xe0)) return 'mp3';
	if (ascii('OggS')) return 'ogg';
	// A cartridge is a WebAssembly module, `\0asm` and its version, a little endian 1.
	if (starts([0x00, 0x61, 0x73, 0x6d, 1, 0, 0, 0])) return 'wasm';
	return null;
}

/** The name a file has by its content, `<sha256>`. */
export async function hashOf(file: Blob): Promise<string> {
	const hash = await crypto.subtle.digest('SHA-256', await file.arrayBuffer());
	return [...new Uint8Array(hash)].map((byte) => byte.toString(16).padStart(2, '0')).join('');
}

/** Whether a string is an asset's name. */
export const isAsset = (name: unknown): name is Asset =>
	typeof name === 'string' && /^asset:\/\/[0-9a-f]{64}\.[a-z0-9]{2,5}$/.test(name);

/**
 * Sends a file to the world, which names it by its content. A builder's and
 * an admin's: the key says who. Throws a `Refused` with the server's code:
 * `level`, `kind`, `size`, `unreachable`, `not_now` or `full` when it could
 * not be kept, or the code of the owner that refused the file after reading it.
 */
export async function upload(file: Blob, key: string): Promise<Asset> {
	let response: Response;
	try {
		response = await fetch('/api/files', {
			method: 'POST',
			headers: key ? { authorization: `Bearer ${key}` } : {},
			body: file
		});
	} catch {
		throw new Refused('unreachable');
	}
	const body: unknown = await response.json().catch(() => null);
	if (!response.ok) {
		const code = (body as { error?: unknown } | null)?.error;
		throw new Refused(typeof code === 'string' ? code : 'unreachable');
	}
	const asset = (body as { asset?: unknown } | null)?.asset;
	if (!isAsset(asset)) throw new Refused('unreachable');
	return asset;
}

/**
 * Has the world take a file from its host by the pass that came with it, none
 * of its bytes passing by here. False when its bytes are to be sent: the host
 * has no such file, or
 * the world reads one of its kind before it keeps it. Throws a `Refused` as `upload` does.
 */
export async function bring(asset: Asset, pass: string, key: string): Promise<boolean> {
	const response = await fetch(assetUrl(asset, '/api/files'), {
		method: 'POST',
		headers: key ? { authorization: `Bearer ${key}` } : {},
		body: pass
	}).catch(() => null);
	if (response?.ok) return true;
	const code = ((await response?.json().catch(() => null)) as { error?: unknown } | null)?.error;
	if (code === 'elsewhere') return false;
	throw new Refused(typeof code === 'string' ? code : 'unreachable');
}

/** Where an asset is read from: `asset://x` under the base the world's description names. */
export function assetUrl(asset: Asset, files: string): string {
	return `${files.replace(/\/$/, '')}/${asset.slice('asset://'.length)}`;
}

/**
 * Whether the world holds an asset. The world itself is asked, wherever its
 * files are read from: a cache there may keep for long that it lacks one that
 * is about to be sent. The browser's own is left out too: it may keep one from
 * before the world was put back to an earlier day. Throws a `Refused`, `unreachable`, when it does not say.
 */
export async function isHeld(asset: Asset): Promise<boolean> {
	const response = await fetch(assetUrl(asset, '/files'), { method: 'HEAD', cache: 'no-store' }).catch(() => null);
	if (!response || (!response.ok && response.status !== 404)) throw new Refused('unreachable');
	return response.ok;
}

/**
 * What an asset weighs, asked of the world, which says it with none of its
 * bytes. One that does not say is read whole. Throws a `Refused`, `unreachable`.
 */
export async function lengthOf(asset: Asset, files: string): Promise<number> {
	const response = await fetch(assetUrl(asset, '/files'), { method: 'HEAD', cache: 'no-store' }).catch(() => null);
	const said = response?.ok ? Number(response.headers.get('content-length')) : 0;
	return said > 0 ? said : (await download(asset, files)).size;
}

/** The bytes of an asset the world holds. Throws a `Refused`, `unreachable`, when it does not come whole. */
export async function download(asset: Asset, files: string): Promise<Blob> {
	const response = await fetch(assetUrl(asset, files)).catch(() => null);
	const blob = response?.ok ? await response.blob().catch(() => null) : null;
	if (!blob) throw new Refused('unreachable');
	return blob;
}

/** Gives a file to the person, the browser's download. */
export function give(file: Blob, name: string): void {
	const link = document.createElement('a');
	link.href = URL.createObjectURL(file);
	link.download = name;
	link.click();
	setTimeout(() => URL.revokeObjectURL(link.href), 0);
}

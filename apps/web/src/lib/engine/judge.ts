/**
 * What a plugin asks of a file before it is placed: whether a world would
 * take it, and the cover of a cartridge. The engine answers, the one a world
 * runs, wherever the files are kept.
 */
import { isAsset, kindOf, type Asset } from '$lib/files';
import { Refused } from '$lib/instance';
import { checkCartridge, loadEngine, readCover, type CartridgeCover } from '.';

/**
 * The engine weighs a 3D model, the budget being the one it draws by, and the
 * cartridges' engine holds a cartridge to the contract the world holds it to.
 * With no engine built there is nothing to place it in.
 */
export async function weigh(file: Blob): Promise<void> {
	const bytes = new Uint8Array(await file.arrayBuffer());
	const refused = kindOf(bytes.subarray(0, 16)) === 'wasm' ? await checkCartridge(bytes) : (await loadEngine())?.weigh(bytes);
	if (refused) throw new Refused(refused);
}

/**
 * Reads the covers of cartridges, each file read by `read`. A file named by
 * its content never changes: its cover is read once a page. One that could
 * not be read is asked again next time.
 */
export function covers(read: (cart: Asset) => Promise<Blob>): (cart: string) => Promise<CartridgeCover | null> {
	const held = new Map<string, Promise<CartridgeCover | null>>();
	return (cart) => {
		if (!isAsset(cart)) return Promise.resolve(null);
		let cover = held.get(cart);
		if (!cover) {
			const name = cart.slice('asset://'.length).replace(/\.wasm$/, '');
			cover = read(cart)
				.then((file) => file.arrayBuffer())
				.then((bytes) => readCover(new Uint8Array(bytes), name))
				.catch(() => {
					held.delete(cart);
					return null;
				});
			held.set(cart, cover);
		}
		return cover;
	};
}

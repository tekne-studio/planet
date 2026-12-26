// Lays the trees and bushes that grow and writes their files, which every
// client carries:
//   bun run trees          whether the committed files are what the drawings lay
//   bun run trees --write  writes them. Another trunk is another wall to a
//                          body: gaia's version rises with it
// A platform's own sines lay the leaves, so another machine may lay a few
// elsewhere: the committed files are the trees, and no gate lays them again.
import { join } from 'node:path';
import { ROOT } from './lib';
import { file } from './trees/file';
import { fitted } from './trees/lay';
import { MODELS } from './trees/models';

const INTO = join(ROOT, 'crates/gaia/src/flora/models');
const write = process.argv.includes('--write');

let stale = 0;
for (const [name, drawing] of Object.entries(MODELS)) {
	const plant = fitted(drawing);
	const laid = file(plant);
	const path = join(INTO, `${name}.bin`);
	const kept = Bun.file(path);
	const same = (await kept.exists()) && Buffer.from(laid).equals(Buffer.from(await kept.arrayBuffer()));
	if (write) await Bun.write(path, laid);
	else if (!same) stale++;
	const { quads, hearts, leaves } = plant;
	const triangles = quads.length * 2 + hearts.length * 20 + leaves.length * 3;
	console.log(
		`${name}: ${triangles} triangles, ${leaves.length} leaves, ${plant.top.toFixed(2)} m tall, ${plant.wide.toFixed(2)} m wide, ${laid.length} bytes${same ? '' : write ? ', written' : ', STALE'}`
	);
}
if (stale) process.exit(1);

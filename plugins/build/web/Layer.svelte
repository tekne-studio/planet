<script lang="ts">
	import type { LayerProps } from '$lib/plugins/plugin';
	import Panel from './Panel.svelte';
	import { buildFile, download, nameOf } from './file';
	import { parseCopied, parseHand, parseHistory, parseOver, parseRefused, parseStroke, type Base, type Copied, type Edge, type Finish, type Refusal, type Tool } from './protocol';

	// Building over the world: what the plugin says is in hand, whether a
	// volume stands under the body, why it last refused, and what there is to
	// take back. A front end only: it shows
	// those and asks for others, and what a tool, a stroke and a platform do
	// is the plugin's crate's.
	let { seam, builds, palette }: LayerProps = $props();

	let tool = $state<Tool | null>(null);
	let paint = $state(0);
	let finish = $state<Finish>('matte');
	let edge = $state<Edge>('none');
	let platform = $state(16);
	let volume = $state(false);
	let stroke = $state<[number, number, number] | null>(null);
	let refused = $state<Refusal | null>(null);
	let history = $state({ undo: false, redo: false });
	let reach = $state<number | null>(null);
	let copied = $state<Copied | null>(null);
	// What is under way with the copy, for its button to wait on.
	let busy = $state<'copy' | 'save' | null>(null);
	let unread = $state(false);

	$effect(() => {
		const stop = seam.listen((kind, event) => {
			if (kind === 'hand') {
				const hand = parseHand(event);
				if (hand) ({ tool, paint, finish, edge, platform } = hand);
				// The engine shows no reach once the tool is put down.
				if (!tool) [reach, copied] = [null, null];
			} else if (kind === 'over') volume = parseOver(event) ?? volume;
			else if (kind === 'stroke') stroke = parseStroke(event);
			else if (kind === 'refused') {
				refused = parseRefused(event);
				if (busy === 'copy') busy = null;
			} else if (kind === 'copied') {
				copied = parseCopied(event);
				if (busy === 'copy') busy = null;
			}
			else if (kind === 'history') history = parseHistory(event) ?? history;
		});
		// What is in hand was said before this layer listened: ask for it.
		seam.command('state');
		return stop;
	});

	function take(next: Tool | null) {
		refused = null;
		seam.command('take', { tool: next });
	}

	function lay(base: Base) {
		refused = null;
		seam.command('lay', { base });
	}

	function setReach(next: number | null) {
		[refused, unread, copied, reach] = [null, false, null, next];
		seam.command('reach', { reach: next });
	}

	function copy() {
		[refused, unread, copied, busy] = [null, false, null, 'copy'];
		seam.command('copy');
	}

	async function save() {
		if (!copied) return;
		[refused, unread, busy] = [null, false, 'save'];
		try {
			download(await buildFile(seam, copied), nameOf(new Date()));
		} catch {
			// What the engine refuses it says itself; the rest is a file the
			// world did not give.
			unread = refused === null;
		} finally {
			busy = null;
		}
	}

	function openVolume() {
		refused = null;
		seam.command('open');
	}

	function closeVolume() {
		refused = null;
		seam.command('close');
	}
</script>

{#if builds}
	<Panel
		{tool}
		{paint}
		{finish}
		{edge}
		{platform}
		{palette}
		{volume}
		{stroke}
		{refused}
		{history}
		{reach}
		{copied}
		{busy}
		{unread}
		onbuild={take}
		onpaint={(next) => seam.command('paint', { paint: next })}
		onfinish={(next) => seam.command('finish', { finish: next })}
		onedge={(next) => seam.command('edge', { edge: next })}
		onplatform={(side) => {
			if (reach !== null) setReach(null);
			seam.command('platform', { side });
		}}
		onreach={setReach}
		oncopy={copy}
		onsave={save}
		onlay={lay}
		onopenvolume={openVolume}
		onclosevolume={closeVolume}
		onundo={() => seam.command('undo')}
		onredo={() => seam.command('redo')}
	/>
{/if}

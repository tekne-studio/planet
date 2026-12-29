<script lang="ts">
	import { openAlone } from '$lib/alone';
	import { whole, type Source } from '$lib/arriving';
	import { Refused } from '$lib/instance';
	import type { LayerProps } from '$lib/plugins/plugin';
	import Panel from './Panel.svelte';
	import { buildFile, download, FORMAT, nameOf, openFile, send, type Along } from './file';
	import {
		parseBrought,
		parseCopied,
		parseCuts,
		parseHand,
		parseHistory,
		parseOver,
		parseRefused,
		parseStroke,
		parseWithin,
		type Base,
		type Brought,
		type Busy,
		type Copied,
		type Cuts,
		type Edge,
		type Finish,
		type Refusal,
		type Stairs,
		type Tool,
		type Within
	} from './protocol';

	// Building over the world: what the plugin says is in hand, whether a
	// volume stands under the body, why it last refused, and what there is to
	// take back. A front end only: it shows
	// those and asks for others, and what a tool, a stroke and a platform do
	// is the plugin's crate's.
	let { seam, builds, palette, dropped, alone, spaces, touch }: LayerProps = $props();

	/** Whether fingers build here: with the volume tool alone, whose work is the panel's and needs no key and no stroke. */
	const fingers = $derived(alone && touch);

	let tool = $state<Tool | null>(null);
	let paint = $state(0);
	let finish = $state<Finish>('matte');
	let edge = $state<Edge>('none');
	let platform = $state(16);
	let stairs = $state<Stairs>({ way: 'auto', width: 4, depth: 2, steps: null });
	let volume = $state(false);
	let stroke = $state<[number, number, number] | null>(null);
	let refused = $state<Refusal | null>(null);
	let history = $state({ undo: false, redo: false });
	let reach = $state<number | null>(null);
	// What stands within the reach shown, null while none is.
	let within = $state.raw<Within | null>(null);
	let copied = $state<Copied | null>(null);
	// The cut set across what is seen alone, null while none is.
	let cuts = $state.raw<Cuts | null>(null);
	// The files the build read from a file brings, for a world without them.
	let along: Along = new Map();
	// Where that build is read from: it may still be on its way.
	let source: Source | null = null;
	// The build in hand to be stood, null when there is none.
	let brought = $state<Brought | null>(null);
	// What is under way with the copy or the build, for its button to wait on.
	let busy = $state<Busy>(null);
	let failed = $state<'unread' | 'unsent' | 'lost' | null>(null);

	$effect(() => {
		const stop = seam.listen((kind, event) => {
			if (kind === 'hand') {
				const hand = parseHand(event);
				if (hand) ({ tool, paint, finish, edge, platform, stairs } = hand);
				if (fingers && tool && tool !== 'volume') take('volume');
				// The engine shows a reach with the volume tool alone.
				if (tool !== 'volume') reach = null;
			} else if (kind === 'over') volume = parseOver(event) ?? volume;
			else if (kind === 'stroke') stroke = parseStroke(event);
			else if (kind === 'refused') {
				refused = parseRefused(event);
				if (busy === 'copy' || busy === 'stand' || busy === 'raze') busy = null;
			} else if (kind === 'within') within = parseWithin(event);
			else if (kind === 'razed') {
				if (busy === 'raze') busy = null;
			} else if (kind === 'cuts') cuts = parseCuts(event);
			else if (kind === 'copied') {
				copied = parseCopied(event);
				along = new Map();
				source?.leave();
				source = null;
				if (busy === 'copy') busy = null;
			} else if (kind === 'brought') {
				brought = parseBrought(event);
				if (!brought && busy === 'stand') busy = null;
			}
			else if (kind === 'history') history = parseHistory(event) ?? history;
		});
		// What is in hand was said before this layer listened: ask for it.
		seam.command('state');
		return stop;
	});

	// What was asked of the world and not answered went with the link.
	$effect(() => {
		if (dropped && (busy === 'copy' || busy === 'stand' || busy === 'raze')) busy = null;
	});

	function take(next: Tool | null) {
		refused = null;
		seam.command('take', { tool: next });
	}

	function lay(base: Base) {
		refused = null;
		seam.command('lay', { base });
	}

	function climb(solid: boolean) {
		refused = null;
		seam.command('climb', { solid });
	}

	/** Shows how far around the body, and lets go of what an earlier copy held. */
	function setReach(next: number) {
		copied = null;
		showReach(next);
	}

	function showReach(next: number) {
		[refused, failed, reach] = [null, null, next];
		seam.command('reach', { reach: next });
	}

	function copy(parts: boolean) {
		[refused, failed, copied, busy] = [null, null, null, 'copy'];
		seam.command('copy', { parts });
	}

	async function save() {
		await write('save', async (file) => download(await file, nameOf(new Date())));
	}

	/** Keeps the copy as a new space of the person's, or gives them the file they would have instead. */
	function keep() {
		return write('keep', async (building) => {
			const file = await building;
			if (await seam.keep(file, FORMAT)) download(file, nameOf(new Date()));
		});
	}

	function seeAlone() {
		return write('save', (file) => openAlone(() => file));
	}

	/** Hands on the file of what was copied, the button waiting on it. */
	async function write(what: 'save' | 'keep', hand: (file: Promise<Blob>) => Promise<void>) {
		if (!copied) return;
		[refused, failed, busy] = [null, null, what];
		try {
			await hand(buildFile(seam, copied));
		} catch {
			// What the engine refuses it says itself; the rest is a file the
			// world did not give.
			failed = refused === null ? 'unread' : null;
		} finally {
			busy = null;
		}
	}

	/** Brings a space of the person's: its build is opened as one from the disk is. */
	async function openSpace() {
		[refused, failed, busy] = [null, null, 'space'];
		const brought = await seam.space(FORMAT);
		if (brought) await openBuild(brought.file);
		else busy = null;
	}

	async function openBuild(from: Source) {
		[refused, failed, busy] = [null, null, 'open'];
		try {
			({ copied, along } = await openFile(seam, from));
			source = from;
			seam.command('bring');
		} catch (error) {
			from.leave();
			const code = error instanceof Refused ? error.code : 'damaged';
			if (code === 'unreachable') failed = 'lost';
			else refused = parseRefused({ reason: code });
		} finally {
			busy = null;
		}
	}

	function change(kind: string, body: Record<string, unknown>) {
		[refused, failed] = [null, null];
		seam.command(kind, body);
	}

	// Its files go first, so nothing that lands shows a picture the world
	// does not hold. It stays where it is seen meanwhile.
	async function stand() {
		change('hold', { on: true });
		busy = 'stand';
		try {
			await send(seam, along);
			// Dropped while its files went, there is nothing to stand.
			if (brought) seam.command('stand');
			else busy = null;
		} catch {
			[failed, busy] = ['unsent', null];
		}
	}

	/** Sets a cut, or none. The engine lets go of the copy's reach for it. */
	function cut(height: number | null) {
		if (height !== null) reach = null;
		change('cut', { height });
	}

	function openVolume() {
		refused = null;
		seam.command('outline', { on: false });
		seam.command('open');
	}

	function raze(what: { cells: boolean; parts: boolean }) {
		[refused, failed, busy] = [null, null, 'raze'];
		seam.command('raze', what);
	}
</script>

{#if builds || fingers}
	<Panel
		{fingers}
		{tool}
		{paint}
		{finish}
		{edge}
		{platform}
		{stairs}
		{palette}
		{volume}
		{stroke}
		{refused}
		{history}
		{reach}
		{within}
		{copied}
		{cuts}
		{busy}
		{failed}
		{brought}
		{dropped}
		{alone}
		onbuild={take}
		onpaint={(next) => seam.command('paint', { paint: next })}
		onfinish={(next) => seam.command('finish', { finish: next })}
		onedge={(next) => seam.command('edge', { edge: next })}
		onplatform={(side) => seam.command('platform', { side })}
		onreach={setReach}
		onrazereach={showReach}
		oncopy={copy}
		onsave={save}
		onkeep={spaces ? keep : undefined}
		onalone={seeAlone}
		onopenfile={(file) => openBuild(whole(file))}
		onspace={spaces ? openSpace : undefined}
		onbring={() => change('bring', {})}
		onturn={(quarters) => change('turn', { quarters })}
		onshift={(by) => change('shift', { by })}
		onmeet={(footing) => change('meet', { footing })}
		onhold={(on) => change('hold', { on })}
		onstand={stand}
		ondrop={() => change('drop', {})}
		onlay={lay}
		oncut={cut}
		oncutoff={() => change('cut_off', {})}
		onstairs={(next) => seam.command('stairs', { ...next })}
		onclimb={climb}
		onopenvolume={openVolume}
		onoutline={(on) => seam.command('outline', { on })}
		onraze={raze}
		onundo={() => seam.command('undo')}
		onredo={() => seam.command('redo')}
	/>
{/if}

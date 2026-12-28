<script lang="ts">
	import { onMount, type Component } from 'svelte';
	import { replaceState } from '$app/navigation';
	import { handed } from '$lib/alone';
	import { games } from '$lib/games';
	import { covers, weigh } from '$lib/engine/judge';
	import { offered, wornAvatar } from '$lib/avatar';
	import { Alert, IconButton, Veil } from '$lib/ds';
	import { isPluginEvent, loadEngine, type Anchor, type Engine, type EngineEvent, type Mode } from '$lib/engine';
	import { Acting } from '$lib/engine/acts.svelte';
	import { ended } from '$lib/engine/ended.svelte';
	import Exchange from '$lib/engine/Exchange.svelte';
	import Gone from '$lib/engine/Gone.svelte';
	import ActingDrawn from '$lib/engine/Acting.svelte';
	import Buttons from '$lib/engine/Buttons.svelte';
	import Touch from '$lib/engine/Touch.svelte';
	import { filled, presetName } from '$lib/engine/settings';
	import { picked, readGpu } from '$lib/engine/start';
	import { t } from '$lib/i18n';
	import { Keep } from '$lib/keep';
	import { kept } from '$lib/kept';
	import { Refused } from '$lib/instance';
	import { addressOf, asked, doorOf, mundosOf, pictureOf, Space, type Choice } from '$lib/space';
	import { plugins } from '$lib/plugins';
	import { layerProps, type AloneProps, type AloneSpace, type LayerProps, type Reads, type Seam } from '$lib/plugins/plugin';
	import { touch } from '$lib/touch.svelte';

	// A file seen alone: the engine of a world with no world, no server and
	// no socket. What a file is, and how it is opened and saved, is the
	// plugin's that brings a view of it, and the layers of a world that change
	// what stands are here too. This page holds the canvas, the engine, the files,
	// which a world's server would keep, and the two ways to see it: an eye
	// that turns about it, and one's own body.

	type Hear = Parameters<Seam['listen']>[0];
	type Status = 'loading' | 'missing' | 'failed' | 'gone' | 'unreached' | 'running';

	let canvas: HTMLCanvasElement | undefined = $state();
	let status = $state<Status>('loading');
	let engine = $state.raw<Engine>();
	const acting = new Acting();
	/** Whether one's own body walks it, as the engine last said. */
	let walks = $state(false);
	let dressed = false;
	/** Whether a plugin has the pointer, and its panel open. As in a world, one panel is open at a time. */
	let holding = $state(false);

	/** Goes in with one's own body, or back out. The first time in, it is dressed as this browser keeps it. */
	function walk(on: boolean) {
		engine?.walk_alone(on);
		canvas?.focus();
	}

	/** Dresses the body the first time it is seen. */
	function dress() {
		if (dressed) return;
		dressed = true;
		void offered().then((offer) => {
			const path = wornAvatar('', offer);
			if (path) engine?.command({ type: 'set_avatar', path });
		});
	}

	function onKey(event: KeyboardEvent) {
		// A game played has its keys, this one among them.
		if (event.code !== 'KeyV' || event.repeat || event.metaKey || event.ctrlKey || event.altKey || acting.lent || status !== 'running') return;
		// A field being typed in has it too, and so does whatever a dialog asks.
		if (event.target instanceof Element && event.target.closest('input, textarea, select, dialog')) return;
		walk(!walks);
	}

	// A game played goes in what a touch screen's pad leaves clear.
	$effect(() => engine?.set_clear(touch.current && acting.lent ? acting.clear : null));
	let shown = $state.raw<{ View: Component<AloneProps>; props: Omit<AloneProps, 'walks' | 'touch' | 'handed'>; layers: { name: string; Layer: Component<LayerProps>; props: LayerProps }[] }>();
	let palette = $state.raw<string[]>([]);
	let anchors = $state.raw<Anchor[]>([]);
	let mode = $state<Mode>('walk');
	let stats = $state.raw<Extract<EngineEvent, { type: 'stats' }> | null>(null);

	/** The core's readings where nobody else is: no link, no peers, and whoever looks builds, on a screen with keys. */
	const reads: Reads = {
		online: () => false,
		dropped: () => false,
		alone: () => true,
		spaces: () => false,
		me: () => null,
		builds: () => !touch.current,
		touch: () => touch.current,
		palette: () => palette,
		peers: () => [],
		anchors: () => anchors,
		mode: () => mode,
		lent: () => acting.lent,
		speed_mps: () => stats?.speed_mps ?? null,
		altitude_m: () => stats?.altitude_m ?? null,
		pace: () => stats?.pace ?? null
	};

	/** The files this page keeps, and tells the engine of. */
	const keep = new Keep((name, url) => engine?.give_file(name, url));

	/** The file handed over in the address. One that is gone by now is none. */
	async function handedOver(): Promise<Blob | null> {
		const url = handed(location.hash, location.origin);
		if (!url) return null;
		// Its address goes with the page that made it: a reload has none.
		replaceState(location.pathname, {});
		return fetch(url).then(
			(answer) => answer.blob(),
			() => null
		);
	}

	/**
	 * The space the address asks for, where this instance serves spaces. A
	 * page with no pass, or one mundos no longer takes, goes back to it for
	 * another: null then too, with the page on its way out.
	 */
	async function spaceAsked(): Promise<{ space: Space; file: Blob | null } | 'leaving' | null> {
		const wanted = asked(location);
		const mundos = wanted && (await mundosOf());
		if (!wanted || !mundos) return null;
		const { id, pass } = wanted;
		// What the door left in the address stays here alone.
		replaceState(addressOf(id), {});
		if (!pass) {
			location.replace(doorOf(mundos, id));
			return 'leaving';
		}
		const space = await Space.open(mundos, id, pass);
		return { space, file: await space.file() };
	}

	/** A save that met the account's limit, while the person says what leaves for it. */
	let meeting = $state.raw<{ space: Space; full: object; answer: (choice: Choice) => void } | null>(null);

	function choose(space: Space, full: object): Promise<Choice> {
		return new Promise((done) => {
			meeting = {
				space,
				full,
				answer(choice) {
					meeting = null;
					canvas?.focus();
					done(choice);
				}
			};
		});
	}

	/** A space that stands with no picture on the list: brought from a file, nobody has seen it yet. */
	let unpictured: Space | null = null;

	/** What is built, whole and from out of it, wherever the person is in it. */
	const portrait = async () => (canvas ? pictureOf(canvas, (copy) => engine?.portrait(copy)) : null);

	async function picture() {
		const space = unpictured;
		unpictured = null;
		const seen = space && (await portrait());
		if (seen) await space.cover(seen).catch(() => {});
	}

	/** A space as the view of it is handed it: a save leaves its picture on the list too. */
	const aloneSpace = (space: Space): AloneSpace => ({
		name: space.name,
		list: space.list,
		rename: (name) => space.rename(name),
		async save(saving) {
			const picture = await portrait();
			await space.save(saving, (full) => choose(space, full));
			// The space is saved: one with yesterday's picture is no failure to say.
			if (picture) await space.cover(picture).catch(() => {});
		},
		stands: () => (unpictured = space.pictured ? null : space)
	});

	onMount(() => {
		let gone = false;
		const hearing = new Map<string, Set<Hear>>();

		(async () => {
			const opened = await spaceAsked();
			if (opened === 'leaving') return;
			const file = opened ? opened.file : await handedOver();
			const plugin = plugins.find((plugin) => plugin.alone);
			const [module, View, shipped] = await Promise.all([loadEngine(), plugin?.alone?.(), games()]);
			if (gone) return;
			if (!module || !canvas || !plugin || !View) {
				status = 'missing';
				return;
			}
			// The picture this browser kept from a world, else the light one.
			const presets = module.presets();
			const named = presetName(kept('preset'));
			const { effects } = picked(presets, { effects: filled(kept('effects'), presets, named), named }, true);
			const made = await module.create(
				canvas,
				(event) => {
					acting.hear(event);
					if (event.type === 'pointer_changed') holding = event.plugin !== null;
					if (event.type === 'alone_walked') {
						walks = event.on;
						if (walks) dress();
					} else if (event.type === 'mode_changed') mode = event.mode;
					else if (event.type === 'settled') void picture();
					else if (event.type === 'palette') palette = event.colors;
					else if (event.type === 'stats') stats = event;
					else if (event.type === 'anchors') anchors = event.anchors;
					if (!isPluginEvent(event)) return;
					const dot = event.type.indexOf('.');
					for (const hear of [...(hearing.get(event.type.slice(0, dot)) ?? [])]) hear(event.type.slice(dot + 1), event);
				},
				{ ...readGpu(kept('gpu')), effects }
			);
			if (gone) return made.free();
			engine = made;
			made.stand_alone();
			for (const { cart, url } of shipped) keep.ships(cart, url);
			const read = (asset: string) => keep.read(asset);
			const cover = covers(read);
			const seamOf = (name: string): Seam => ({
				command: (kind, body = {}) => made.command({ ...body, type: `${name}.${kind}` }),
				listen(hear) {
					const heard = hearing.get(name) ?? new Set();
					hearing.set(name, heard.add(hear));
					return () => heard.delete(hear);
				},
				core: (command) => made.command(command),
				release() {
					if (document.pointerLockElement === canvas) document.exitPointerLock();
				},
				take: () => canvas?.focus(),
				read,
				upload: (file) => keep.upload(file),
				holds: async (asset) => keep.holds(asset),
				weigh,
				cabinetTemplate: async () => module.cabinetTemplate(),
				cover,
				// No world names a page to bring one from: `spaces` says so.
				space: async () => null,
				keep: () => Promise.reject(new Refused('unreachable'))
			});
			const layers = plugins.flatMap(({ name, Layer, alters }) => (Layer && alters ? [{ name, Layer, props: layerProps(seamOf(name), reads) }] : []));
			shown = { View, props: { seam: seamOf(plugin.name), give: (name, held) => keep.give(name, held), walk, back: () => made.command({ type: 'put_down' }), file, space: opened && aloneSpace(opened.space) }, layers };
			status = 'running';
			// Its keys work with no click before them.
			canvas.focus();
		})().catch((error) => {
			const code = error instanceof Refused ? error.code : null;
			status = code === null ? 'failed' : code === 'not_found' ? 'gone' : 'unreached';
		});

		return () => {
			gone = true;
			engine?.free();
			keep.free();
		};
	});
</script>

<svelte:head>
	<title>{shown?.props.space ? shown.props.space.name || t('alone.space') : t('alone.title')} · {t('common.appName')}</title>
</svelte:head>

<svelte:window onkeydown={onKey} />

<main class:walks>
	<canvas bind:this={canvas} tabindex="0" aria-label={t('alone.canvas')}></canvas>
	<!-- Kept while a game or a picture has the screen, and out of its way. -->
	<div hidden={acting.lent}>
		<!-- Gone with the engine, and its word before a page is left with it: what was not saved is past keeping. -->
		{#if shown && !ended.is}<shown.View {...shown.props} {walks} touch={touch.current} handed={holding} />{/if}
	</div>
	{#each shown?.layers ?? [] as { name, Layer, props } (name)}<Layer {...props} />{/each}
	{#if status === 'running' && !acting.lent}
		<Buttons touch={touch.current}>
			<IconButton icon={walks ? 'rotate-3d' : 'person-standing'} label="{t(walks ? 'alone.orbit' : 'alone.walk')} · V" onclick={() => walk(!walks)} />
		</Buttons>
		{#if walks && touch.current}
			<Touch flying={mode === 'fly'} onkey={(code, down) => engine?.key(code, down)} />
		{/if}
	{/if}
	{#if meeting}<Exchange space={meeting.space} full={meeting.full} onchoose={meeting.answer} />{/if}
	{#if ended.is}<Gone body={t(shown?.props.space ? 'alone.gone.space' : 'alone.gone')} />{/if}
	<ActingDrawn {acting} {plugins} touch={touch.current} onkey={(code, down) => engine?.key(code, down)} />
	<Veil lifted={status === 'running'} busy word={status === 'loading' ? t('engine.loading') : undefined} children={status === 'loading' ? undefined : alerts} />
</main>

{#snippet alerts()}
	{#if status === 'missing'}
		<Alert title={t('engine.missing.title')}>{t('engine.missing.body')} <code>bun run wasm</code></Alert>
	{:else if status === 'gone'}
		<Alert variant="danger" title={t('alone.missing.title')}>{t('alone.missing.body')}</Alert>
	{:else if status === 'unreached'}
		<Alert variant="danger" title={t('alone.unreached.title')}>{t('alone.unreached.body')}</Alert>
	{:else if status === 'failed'}
		<Alert variant="danger" title={t('engine.failed.title')}>{t('engine.failed.body')}</Alert>
	{/if}
{/snippet}

<style>
	main {
		position: fixed;
		inset: 0;
		background: var(--bg-inset);
	}
	canvas {
		display: block;
		width: 100%;
		height: 100%;
		outline: none;
		cursor: grab;
		/* A finger on it is the engine's: it turns and nears what is seen. */
		touch-action: none;
	}
	canvas:active {
		cursor: grabbing;
	}
	.walks canvas {
		cursor: auto;
	}
</style>

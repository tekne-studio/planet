<script lang="ts">
	import { onMount, type Component } from 'svelte';
	import { innerHeight, innerWidth } from 'svelte/reactivity/window';
	import { replaceState } from '$app/navigation';
	import { handed } from '$lib/alone';
	import { games } from '$lib/games';
	import { covers } from '$lib/engine/judge';
	import { clearOf } from '$lib/engine/clear';
	import { Frame, typing } from '$lib/engine/frame.svelte';
	import Avatars from '$lib/engine/Avatars.svelte';
	import Help from '$lib/engine/Help.svelte';
	import LightPanel from '$lib/engine/Light.svelte';
	import Settings from '$lib/engine/Settings.svelte';
	import Top from '$lib/engine/Top.svelte';
	import { loudnessDefaults } from '$lib/engine/settings';
	import type { Chosen } from '$lib/avatar-view';
	import { Preferences } from '$lib/engine/preferences.svelte';
	import { offered, wornAvatar } from '$lib/avatar';
	import { Alert, Button, IconButton, Side, Veil } from '$lib/ds';
	import { loadEngine, type Engine, type Light } from '$lib/engine';
	import { ended } from '$lib/engine/ended.svelte';
	import Exchange from '$lib/engine/Exchange.svelte';
	import Gone from '$lib/engine/Gone.svelte';
	import ActingDrawn from '$lib/engine/Acting.svelte';
	import Buttons from '$lib/engine/Buttons.svelte';
	import Touch from '$lib/engine/Touch.svelte';
	import { askGraphics, classify, weak } from '$lib/engine/machine';
	import { readGpu } from '$lib/engine/start';
	import { t } from '$lib/i18n';
	import { Keep } from '$lib/keep';
	import { keep as keepHere, kept } from '$lib/kept';
	import { Refused } from '$lib/instance';
	import { Portraits } from '$lib/portraits';
	import { linkOf, Visit, visiting, visitOf } from '$lib/visit';
	import { addressOf, asked, doorOf, mundosOf, PARTING_BYTES, pictureOf, Space, type Choice } from '$lib/space';
	import { plugins } from '$lib/plugins';
	import type { AloneProps, AloneSpace, LayerProps, VisitProps } from '$lib/plugins/plugin';
	import { touch } from '$lib/touch.svelte';

	// A file seen alone: the engine of a world with no world, no server and
	// no socket. What a file is, and how it is opened and saved, is the
	// plugin's that brings a view of it, and the layers of a world that change
	// what stands are here too. A space another person published has a view of
	// its own, and nothing changes it. This page holds the canvas, the engine, the files,
	// which a world's server would keep, and the two ways to see it: an eye
	// that turns about it, and one's own body.

	type Status = 'loading' | 'missing' | 'failed' | 'gone' | 'unreached' | 'running';

	let canvas: HTMLCanvasElement | undefined = $state();
	let status = $state<Status>('loading');
	/** The address asks for a space, one's own or a published one: what the page says while it is on its way. */
	const spaceward = Boolean(asked(location) || visiting(location));
	let engine = $state.raw<Engine>();
	/** Whether one's own body walks it, as the engine last said. */
	let walks = $state(false);
	/** Whether the eye from outside was taken off the middle of it, as the engine last said. */
	let panned = $state(false);
	let dressed = false;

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
			worn = wornAvatar('', offer);
			if (worn) engine?.command({ type: 'set_avatar', path: worn });
		});
	}

	/** The light what is built is seen in. */
	let light = $state<Light>('day');
	$effect(() => engine?.command({ type: 'set_light', light }));

	/** The avatar worn, one of this version's; and whether it is being chosen. */
	let worn = $state<string | null>(null);
	let dressing = $state(false);

	function chooseAvatar() {
		frame.show(null);
		dressing = true;
		frame.release();
	}

	/** This browser keeps it for a world's visit too. */
	function wear({ avatar }: Chosen) {
		[worn, dressed] = [avatar, true];
		keepHere('avatar', avatar);
		engine?.command({ type: 'set_avatar', path: avatar });
	}

	function onKey(event: KeyboardEvent) {
		// A dialog has the keys while it is open.
		if (dressing || meeting || ended.is || status !== 'running') return;
		frame.key(event);
		// A game played has its keys, this one among them.
		if (event.repeat || event.metaKey || event.ctrlKey || event.altKey || acting.lent || typing(event.target)) return;
		if (event.code === 'KeyV') walk(!walks);
		// Walked, the key is the body's.
		else if (event.code === 'KeyC' && !walks) engine?.centre_alone();
	}

	let shown = $state.raw<{ View: Component<AloneProps>; props: Omit<AloneProps, 'walks' | 'touch'> }>();
	/** Another person's space, in the place of a view that opens and saves. */
	let visited = $state.raw<{ View: Component<VisitProps>; props: VisitProps }>();
	let layers = $state.raw<{ name: string; Layer: Component<LayerProps>; props: LayerProps }[]>([]);

	/** The files this page keeps, and tells the engine of. */
	const keep = new Keep((name, url) => engine?.give_file(name, url));

	/** Nobody else is here: no link, no peers, and whoever looks builds, on a screen with keys. */
	const frame = new Frame(
		{
			command: (command) => engine?.command(command),
			release() {
				if (document.pointerLockElement === canvas) document.exitPointerLock();
			},
			take: () => canvas?.focus()
		},
		{
			read: (asset) => keep.read(asset),
			upload: (file) => {
				owed = true;
				return keep.upload(file);
			},
			// No world, and so no host of its files.
			bring: async () => false,
			length: async (asset) => (await keep.read(asset)).size,
			holds: async (asset) => keep.holds(asset),
			cover: covers((asset) => keep.read(asset)),
			// No world names a page to bring one from: `spaces` says so.
			space: async () => null,
			keep: () => Promise.reject(new Refused('unreachable'))
		},
		{
			online: () => false,
			dropped: () => false,
			alone: () => true,
			spaces: () => false,
			me: () => null,
			builds: () => !touch.current && !visited,
			visits: () => visited !== undefined,
			peers: () => []
		}
	);
	const acting = frame.acting;
	/** What the panel open over a touch screen covers, and where the row across the top ends. */
	let covered = $state.raw<DOMRectReadOnly | null>(null);
	let foot = $state(0);
	// A game played goes in what a touch screen's pad leaves clear, and what is built is seen in what a panel does.
	/** Whether a panel lies over the thumbs, a tool's or that of a build in hand: what they press waits. */
	const thumbed = $derived(touch.current && (frame.open || covered !== null));
	const clear = $derived(acting.lent ? acting.clear : covered && clearOf([innerWidth.current ?? 0, innerHeight.current ?? 0], covered, foot));
	$effect(() => engine?.set_clear(touch.current ? clear : null));
	// Fingers build from outside, where the body hides nothing of what the hand marks.
	$effect(() => engine?.command({ type: 'work_from_outside', on: touch.current }));
	/** What this browser keeps of how the picture is made. */
	const chosen = new Preferences();
	onMount(() => chosen.read());
	$effect(() => {
		if (engine && chosen.wanted) engine.command({ type: 'set_effects', effects: $state.snapshot(chosen.wanted) });
	});
	$effect(() => {
		if (engine && chosen.loudness) engine.set_loudness(chosen.loudness);
	});
	/** A touch screen's pad stands in for the thumbs and the row across the top while a game is played. */
	const pad = $derived(touch.current && acting.lent);
	const altering = plugins.filter((plugin) => plugin.alters);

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

	/**
	 * The visit the address asks for, the same way. One not published is
	 * said by mundos, on the page its link leads to.
	 */
	async function visitAsked(): Promise<{ visit: Visit; file: Blob } | 'leaving' | null> {
		const wanted = visiting(location);
		const mundos = wanted && (await mundosOf());
		if (!wanted || !mundos) return null;
		const { id, pass } = wanted;
		replaceState(visitOf(id), {});
		try {
			if (!pass) throw new Refused('not_found');
			const visit = await Visit.open(mundos, id, pass);
			return { visit, file: await visit.file() };
		} catch (error) {
			if (!(error instanceof Refused) || error.code === 'unreachable' || error.code === 'unavailable') throw error;
			location.replace(linkOf(mundos, id));
			return 'leaving';
		}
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

	/** The pictures of the space open here, on their way to the list. */
	let portraits: Portraits | undefined;
	/** The last picture did not go, and the list shows the one before. */
	let unseen = $state(false);

	/** What is built, whole and from out of it, wherever the person is in it. */
	const portrait = async () => (canvas ? pictureOf(canvas, (copy) => engine?.portrait(copy)) : null);

	async function picture() {
		const space = unpictured;
		unpictured = null;
		const seen = space && (await portrait());
		if (seen) void portraits?.take(seen);
	}

	/** How often a space that saves itself is given a new picture, milliseconds. */
	const PICTURE_MS = 120_000;
	let picturedAt = -PICTURE_MS;

	/** Leaves a picture of what was just saved on the list, now and then. A hidden page draws none. */
	function portrayed() {
		if (document.hidden || performance.now() - picturedAt < PICTURE_MS) return;
		picturedAt = performance.now();
		void portrait().then((picture) => picture && portraits?.take(picture));
	}

	/** Whether a file was given here since the last save: it is sent with the next. */
	let owed = false;
	/** How much the last save said of the build, its files aside; nothing before the first. */
	let weight = Infinity;

	/** A space as the view of it is handed it: a save leaves its picture on the list too. */
	function aloneSpace(space: Space): AloneSpace {
		portraits = new Portraits((picture) => space.cover(picture), (left) => (unseen = left));
		return {
			get name() {
				return space.name;
			},
			list: space.list,
			get light() {
				return light;
			},
			rename: (name) => space.rename(name, (full) => choose(space, full)),
			async save(saving, asked, sending) {
				const met = (full: object) => (asked ? choose(space, full) : Promise.reject(new Refused('full')));
				[owed, weight] = [false, saving.head.size];
				try {
					await space.save(saving, light, met, sending);
				} catch (error) {
					owed = true;
					throw error;
				}
				portrayed();
			},
			get parting() {
				return !owed && weight <= PARTING_BYTES;
			},
			async elsewhere() {
				const theirs = await space.elsewhere();
				if (!theirs) return null;
				const take = () => {
					theirs.take();
					light = space.light;
				};
				return { file: theirs.file, take };
			},
			renew: () => space.renew(),
			overtake: () => space.overtake(),
			anew: () => space.anew(),
			before: () => space.before(),
			async back(id) {
				await space.back(id);
				light = space.light;
				return space.file();
			},
			get place() {
				return space.place;
			},
			link: space.link,
			async publish() {
				const picture = await portrait();
				if (picture) await space.cover(picture);
				portraits?.drop();
				await space.publish();
			},
			unpublish: () => space.unpublish(),
			stands: () => (unpictured = space.pictured ? null : space)
		};
	}

	/**
	 * The seam of the view, answered at once and not at the next frame: a
	 * hidden page draws none, and a space is saved as its page is left.
	 */
	const atOnce = (seam: AloneProps['seam']): AloneProps['seam'] => ({
		...seam,
		command(kind, body) {
			seam.command(kind, body);
			engine?.speak();
		}
	});

	const title = $derived.by(() => {
		if (visited) return visited.props.visit.name;
		if (shown?.props.space) return shown.props.space.name || t('alone.space');
		if (!spaceward) return t('alone.title');
		return t(status === 'loading' ? 'alone.opening' : 'alone.space');
	});

	onMount(() => {
		let gone = false;

		(async () => {
			const seen = await visitAsked();
			const opened = seen ? null : await spaceAsked();
			if (seen === 'leaving' || opened === 'leaving') return;
			light = seen?.visit.light ?? opened?.space.light ?? light;
			const file = seen?.file ?? (opened ? opened.file : await handedOver());
			const plugin = plugins.find((plugin) => plugin.alone && plugin.visit);
			const [module, View, Visited, shipped] = await Promise.all([loadEngine(), plugin?.alone?.(), plugin?.visit?.(), games()]);
			if (gone) return;
			if (!module || !canvas || !plugin || !View || !Visited) {
				status = 'missing';
				return;
			}
			// The picture this browser kept from a world, else what this machine starts a world with.
			const gpu = readGpu(kept('gpu'));
			const effects = chosen.start(module.presets(), touch.current || weak(classify(await askGraphics(gpu))));
			if (gone) return;
			const made = await module.create(
				canvas,
				(event) => {
					frame.hear(event);
					if (event.type === 'settled') void picture();
					else if (event.type === 'alone_walked') {
						walks = event.on;
						if (walks) dress();
					} else if (event.type === 'alone_panned') panned = event.on;
				},
				{ ...gpu, effects }
			);
			if (gone) return made.free();
			engine = made;
			made.stand_alone();
			if (seen) made.only_look();
			for (const { cart, url } of shipped) keep.ships(cart, url);
			const props = { seam: atOnce(frame.layerOf(plugin.name).seam), give: (name: string, held: Blob) => keep.give(name, held) };
			if (seen) visited = { View: Visited, props: { ...props, ...seen } };
			else shown = { View, props: { ...props, walk, file, space: opened && aloneSpace(opened.space) } };
			layers = plugins.flatMap(({ name, Layer, alters }) => (Layer && alters ? [{ name, Layer, props: frame.layerOf(name) }] : []));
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
	<title>{title} · {t('common.appName')}</title>
</svelte:head>

<svelte:window onkeydown={onKey} />

<main class:walks>
	<canvas bind:this={canvas} tabindex="0" aria-label={t('alone.canvas')}></canvas>
	<Side at="left" oncover={(box) => (covered = box)}>
		{#each layers as { name, Layer, props } (name)}<Layer {...props} />{/each}
		{#if frame.opened === 'light' && chosen.wanted}
			{@const wanted = $state.snapshot(chosen.wanted)}
			<LightPanel {light} onlight={(next) => (light = next)} shadows={wanted.shadows} onshadows={(shadows) => chosen.choose({ ...wanted, shadows })} onclose={() => frame.show(null)} />
		{/if}
	</Side>
	{#if status === 'running'}
		<!-- The view is gone with the engine, and its word before a page is left with it: what was not saved is past keeping. -->
		<Top {frame} plugins={altering} hidden={pad} played={acting.lent} bind:foot>
			{#snippet bar()}
				{#if visited}
					<visited.View {...visited.props} />
				{:else if shown && !ended.is}
					<shown.View {...shown.props} {walks} touch={touch.current} />
				{/if}
			{/snippet}
			{#snippet tools()}
				<IconButton icon="sun" label={t('alone.light')} aria-expanded={frame.opened === 'light'} onclick={() => frame.toggle('light')} />
			{/snippet}
			{#snippet corner()}
				<IconButton icon="person-standing" label={t('engine.avatars')} aria-expanded={dressing} onclick={chooseAvatar} />
				<IconButton icon="settings" label={t('engine.settings')} aria-expanded={frame.opened === 'settings'} onclick={() => frame.toggle('settings')} />
				{#if touch.current}
					<IconButton icon="circle-help" label={t('engine.help')} aria-expanded={frame.opened === 'help'} onclick={() => frame.toggle('help')} />
				{/if}
			{/snippet}
		</Top>
		<Help plugins={visited ? [] : altering} alone={walks ? 'in' : 'out'} touch={touch.current} open={frame.opened === 'help'} onopen={() => frame.show('help')} onclose={() => frame.show(null)} />
	{/if}
	{#if unseen && status === 'running' && !acting.lent && !ended.is}
		<div class="unseen" style:top="{foot}px">
			<Alert title={t('alone.unseen.title')}>
				<p>{t('alone.unseen.body')}</p>
				<div class="ways">
					<Button onclick={() => portraits?.again()}>{t('error.retry')}</Button>
					<Button variant="ghost" onclick={() => portraits?.drop()}>{t('common.close')}</Button>
				</div>
			</Alert>
		</div>
	{/if}
	{#if frame.opened === 'settings'}
		<Settings
			effects={chosen.wanted}
			presets={chosen.presets}
			base={chosen.base}
			custom={chosen.custom}
			onpicture={(picture) => chosen.pick(picture)}
			onchange={(next) => chosen.choose(next)}
			fps={frame.stats?.fps}
			loudness={chosen.loudness ?? loudnessDefaults}
			onloudness={(next) => chosen.chooseLoudness(next)}
			life={false}
			onclose={() => frame.show(null)}
		/>
	{/if}
	{#if dressing}
		<Avatars view="" token={null} current={worn ?? ''} onchoose={wear} onclose={() => (dressing = false)} onexpired={() => (dressing = false)} />
	{/if}
	{#if status === 'running' && !acting.lent && !thumbed}
		<Buttons touch={touch.current}>
			<IconButton icon={walks ? 'rotate-3d' : 'person-standing'} label="{t(walks ? 'alone.orbit' : 'alone.walk')} · V" onclick={() => walk(!walks)} />
			{#if panned && !walks}<IconButton icon="locate" label="{t('alone.centre')} · C" onclick={() => engine?.centre_alone()} />{/if}
		</Buttons>
		{#if walks && touch.current}
			<Touch flying={frame.mode === 'fly'} onkey={(code, down) => engine?.key(code, down)} />
		{/if}
	{/if}
	{#if meeting}<Exchange space={meeting.space} full={meeting.full} onchoose={meeting.answer} />{/if}
	{#if ended.is}<Gone body={t(shown?.props.space ? 'alone.gone.space' : 'alone.gone')} />{/if}
	<ActingDrawn {acting} {plugins} touch={touch.current} onkey={(code, down) => engine?.key(code, down)} />
	<Veil lifted={status === 'running'} busy word={status === 'loading' ? t(spaceward ? 'alone.opening' : 'engine.loading') : undefined} children={status === 'loading' ? undefined : alerts} />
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
	.unseen {
		position: absolute;
		left: 50%;
		translate: -50%;
		z-index: var(--z-panel);
		width: max-content;
		max-width: calc(100vw - 2 * var(--sp-4));
		margin-top: var(--sp-3);
	}
	.ways {
		display: flex;
		gap: var(--sp-2);
		margin-top: var(--sp-3);
	}
	.walks canvas {
		cursor: auto;
	}
</style>

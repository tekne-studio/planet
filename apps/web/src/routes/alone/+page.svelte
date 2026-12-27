<script lang="ts">
	import { onMount, type Component } from 'svelte';
	import { replaceState } from '$app/navigation';
	import { handed } from '$lib/alone';
	import { offered, wornAvatar } from '$lib/avatar';
	import { Alert, IconButton, Veil } from '$lib/ds';
	import { isPluginEvent, loadEngine, type Engine } from '$lib/engine';
	import { Acting } from '$lib/engine/acts.svelte';
	import ActingDrawn from '$lib/engine/Acting.svelte';
	import Buttons from '$lib/engine/Buttons.svelte';
	import Touch from '$lib/engine/Touch.svelte';
	import { filled, presetName } from '$lib/engine/settings';
	import { picked, readGpu } from '$lib/engine/start';
	import { t } from '$lib/i18n';
	import { Refused } from '$lib/instance';
	import { kept } from '$lib/kept';
	import { plugins } from '$lib/plugins';
	import type { AloneProps, AloneSeam } from '$lib/plugins/plugin';
	import { touch } from '$lib/touch.svelte';

	// A file seen alone: the engine of a world with no world, no server and
	// no socket. What a file is, and how it is opened, is the plugin's that
	// brings a view of it; this page holds the canvas, the engine, and the
	// two ways to see it: an eye that turns about it, and one's own body.

	type Hear = Parameters<AloneSeam['listen']>[0];
	type Status = 'loading' | 'missing' | 'failed' | 'running';

	let canvas: HTMLCanvasElement | undefined = $state();
	let status = $state<Status>('loading');
	let engine = $state.raw<Engine>();
	const acting = new Acting();
	/** Whether one's own body walks it, as the engine last said, and whether it flies. */
	let walks = $state(false);
	let flies = $state(false);
	let dressed = false;

	/** Goes in with one's own body, or back out. The first time in, it is dressed as this browser keeps it. */
	function walk(on: boolean) {
		engine?.walk_alone(on);
		canvas?.focus();
		if (!on || dressed) return;
		dressed = true;
		void offered().then((offer) => {
			const path = wornAvatar('', offer);
			if (path) engine?.command({ type: 'set_avatar', path });
		});
	}

	function onKey(event: KeyboardEvent) {
		// A game played has its keys, this one among them.
		if (event.code !== 'KeyV' || event.repeat || event.metaKey || event.ctrlKey || event.altKey || acting.lent || status !== 'running') return;
		walk(!walks);
	}

	// A game played goes in what a touch screen's pad leaves clear.
	$effect(() => engine?.set_clear(touch.current && acting.lent ? acting.clear : null));
	let shown = $state.raw<{ View: Component<AloneProps>; props: Omit<AloneProps, 'walks'> }>();

	/** The files a view gave, by name, for it to read back, and where the engine reads each. */
	const files = new Map<string, Blob>();
	const urls = new Map<string, string>();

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

	onMount(() => {
		let gone = false;
		const hearing = new Set<Hear>();

		(async () => {
			const file = await handedOver();
			const plugin = plugins.find((plugin) => plugin.alone);
			const [module, View] = await Promise.all([loadEngine(), plugin?.alone?.()]);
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
					if (event.type === 'alone_walked') walks = event.on;
					else if (event.type === 'mode_changed') flies = event.mode === 'fly';
					if (!isPluginEvent(event) || !event.type.startsWith(`${plugin.name}.`)) return;
					for (const hear of [...hearing]) hear(event.type.slice(plugin.name.length + 1), event);
				},
				{ ...readGpu(kept('gpu')), effects }
			);
			if (gone) return made.free();
			engine = made;
			made.stand_alone();
			const seam: AloneSeam = {
				command: (kind, body = {}) => made.command({ ...body, type: `${plugin.name}.${kind}` }),
				listen(hear) {
					hearing.add(hear);
					return () => hearing.delete(hear);
				},
				async read(asset) {
					const held = files.get(asset.replace('asset://', ''));
					if (!held) throw new Refused('unreachable');
					return held;
				}
			};
			const give = (name: string, blob: Blob) => {
				if (files.has(name)) return;
				const url = URL.createObjectURL(blob);
				files.set(name, blob);
				urls.set(name, url);
				made.give_file(name, url);
			};
			shown = { View, props: { seam, give, file } };
			status = 'running';
		})().catch(() => (status = 'failed'));

		return () => {
			gone = true;
			engine?.free();
			for (const url of urls.values()) URL.revokeObjectURL(url);
		};
	});
</script>

<svelte:head>
	<title>{t('alone.title')} · {t('common.appName')}</title>
</svelte:head>

<svelte:window onkeydown={onKey} />

<main class:walks>
	<canvas bind:this={canvas} tabindex="0" aria-label={t('alone.canvas')}></canvas>
	<!-- Kept while a game or a picture has the screen, and out of its way. -->
	<div hidden={acting.lent}>
		{#if shown}<shown.View {...shown.props} {walks} />{/if}
	</div>
	{#if status === 'running' && !acting.lent}
		<Buttons touch={touch.current}>
			<IconButton icon={walks ? 'rotate-3d' : 'person-standing'} label="{t(walks ? 'alone.orbit' : 'alone.walk')} · V" onclick={() => walk(!walks)} />
		</Buttons>
		{#if walks && touch.current}
			<Touch flying={flies} onkey={(code, down) => engine?.key(code, down)} />
		{/if}
	{/if}
	<ActingDrawn {acting} {plugins} touch={touch.current} onkey={(code, down) => engine?.key(code, down)} />
	<Veil lifted={status === 'running'} busy word={status === 'loading' ? t('engine.loading') : undefined} children={status === 'loading' ? undefined : alerts} />
</main>

{#snippet alerts()}
	{#if status === 'missing'}
		<Alert title={t('engine.missing.title')}>{t('engine.missing.body')} <code>bun run wasm</code></Alert>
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

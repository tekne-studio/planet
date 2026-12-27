<script lang="ts">
	import { Alert, Button, Panel } from '$lib/ds';
	import { Refused } from '$lib/instance';
	import type { AloneProps } from '$lib/plugins/plugin';
	import { onMount } from 'svelte';
	import { buildFile, download, nameOf, openFile } from './file';
	import { parseRefused, type Copied, type Refusal } from './protocol';
	import { t } from './words';

	// A build seen alone: opened from a file chosen, dropped on the page or
	// handed over by a world, looked at from every side, and saved again.
	// Nothing of it can be changed here.
	let { seam, give, walks, file }: AloneProps = $props();

	let copied = $state<Copied | null>(null);
	let busy = $state<'open' | 'save' | null>(null);
	let refused = $state<Refusal | null>(null);
	let picker = $state<HTMLInputElement>();

	async function open(from: Blob) {
		if (busy) return;
		[busy, refused] = ['open', null];
		try {
			const opened = await openFile(seam, from);
			for (const [name, held] of opened.along) give(name, held);
			copied = opened.copied;
			seam.command('alone');
		} catch (error) {
			refused = parseRefused({ reason: error instanceof Refused ? error.code : 'damaged' });
		} finally {
			busy = null;
		}
	}

	async function save() {
		if (!copied || busy) return;
		[busy, refused] = ['save', null];
		try {
			download(await buildFile(seam, copied), nameOf(new Date()));
		} catch (error) {
			refused = parseRefused({ reason: error instanceof Refused ? error.code : 'damaged' });
		} finally {
			busy = null;
		}
	}

	function chosen() {
		const from = picker?.files?.[0];
		if (from) void open(from);
		// The same file chosen again is a change too.
		if (picker) picker.value = '';
	}

	function dropped(event: DragEvent) {
		event.preventDefault();
		const from = event.dataTransfer?.files[0];
		if (from) void open(from);
	}

	onMount(() => {
		// What the engine refuses once a build is read: it does not stand.
		const stop = seam.listen((kind, event) => {
			if (kind === 'refused') refused = parseRefused(event);
		});
		if (file) void open(file);
		return stop;
	});
</script>

<svelte:window ondragover={(event) => event.preventDefault()} ondrop={dropped} />

<Panel title={t('alone.title')}>
	{#if copied}
		<p role="status">{t('copy.holds', { cells: copied.cells, parts: copied.parts })}</p>
		<p>{t(walks ? 'alone.walk' : 'alone.help')}</p>
	{:else}
		<p>{t('alone.empty')}</p>
	{/if}
	{#if refused}<Alert variant="info">{t(`refused.${refused}`)}</Alert>{/if}
	<div class="actions">
		<Button variant="ghost" type="button" disabled={busy === 'save'} loading={busy === 'open'} onclick={() => picker?.click()}>{t('bring.open')}</Button>
		<Button variant="ghost" type="button" disabled={!copied || busy === 'open'} loading={busy === 'save'} onclick={save}>{t('copy.save')}</Button>
	</div>
	<input bind:this={picker} type="file" accept=".build" hidden onchange={chosen} />
</Panel>

<style>
	p {
		margin: 0;
	}
	.actions {
		display: grid;
		gap: var(--sp-2);
	}
</style>

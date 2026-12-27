<script lang="ts">
	import { Alert, Badge, Button, Dialog, Panel } from '$lib/ds';
	import { Refused } from '$lib/instance';
	import type { AloneProps } from '$lib/plugins/plugin';
	import { onMount } from 'svelte';
	import { aloneFile, download, nameOf, openFile, seeAlone } from './file';
	import { parseRefused, type Refusal } from './protocol';
	import { t } from './words';

	// A build seen alone: opened from a file chosen, dropped on the page or
	// handed over by a world, or begun from nothing, and saved to a file of
	// its own. The file it came from is never written. What changes it is the
	// plugin's own layer, beside this.
	let { seam, give, walks, touch, file }: AloneProps = $props();

	/** Whether a build was opened here, or anything changed. */
	let begun = $state(false);
	/** Whether anything was changed since it was opened or saved, as the engine says it. */
	let changed = $state(false);
	/** Whether it came from a world and is in no file yet. */
	let fresh = $state(false);
	const unsaved = $derived(changed || fresh);
	const help = $derived(walks ? 'alone.walk' : begun ? 'alone.help' : 'alone.empty');
	let busy = $state<'open' | 'save' | null>(null);
	let failed = $state<Refusal | 'unread' | null>(null);
	let picker = $state<HTMLInputElement>();
	/** The file to open once losing what is not saved is agreed to. */
	let next = $state.raw<Blob>();
	let asking = $state(false);

	async function open(from: Blob, handed = false) {
		if (busy) return;
		[busy, failed] = ['open', null];
		try {
			const { along } = await openFile(seam, from);
			for (const [name, held] of along) give(name, held);
			await seeAlone(seam);
			[begun, fresh] = [true, handed];
		} catch (error) {
			failed = parseRefused({ reason: error instanceof Refused ? error.code : 'damaged' }) ?? 'damaged';
		} finally {
			busy = null;
		}
	}

	async function save() {
		if (busy) return;
		[busy, failed] = ['save', null];
		try {
			download(await aloneFile(seam), nameOf(new Date()));
			fresh = false;
		} catch (error) {
			failed = parseRefused({ reason: error instanceof Refused ? error.code : null }) ?? 'unread';
		} finally {
			busy = null;
		}
	}

	/** Opens a file, once losing what is not saved is agreed to. */
	function choose(from: Blob | undefined) {
		if (!from || busy) return;
		if (!unsaved) return void open(from);
		[next, asking] = [from, true];
	}

	function chosen() {
		const from = picker?.files?.[0];
		// The same file chosen again is a change too.
		if (picker) picker.value = '';
		choose(from);
	}

	/** Takes a build dropped anywhere before another plugin hears of it. */
	function dropped(event: DragEvent) {
		const file = event.dataTransfer?.files[0];
		if (!file?.name.endsWith('.build')) return;
		event.preventDefault();
		choose(file);
	}

	onMount(() => {
		const stop = seam.listen((kind, event) => {
			if (kind !== 'unsaved') return;
			changed = event.on === true;
			begun ||= changed;
		});
		if (file) void open(file, true);
		return stop;
	});
</script>

<svelte:window
	ondragover={(event) => event.preventDefault()}
	ondropcapture={dropped}
	onbeforeunload={(event) => {
		if (unsaved) event.preventDefault();
	}}
/>

<Panel title={t('alone.title')} corner="top-right">
	{#snippet aside()}
		<span role="status">{#if unsaved}<Badge variant="solid">{t('alone.unsaved')}</Badge>{/if}</span>
	{/snippet}
	<p>{t(touch ? `${help}.touch` : help)}</p>
	{#if failed}<Alert variant="info">{t(failed === 'unread' ? 'alone.unread' : `refused.${failed}`)}</Alert>{/if}
	<div class="actions">
		<Button variant="ghost" type="button" disabled={busy === 'save'} loading={busy === 'open'} onclick={() => picker?.click()}>{t('alone.choose')}</Button>
		<Button variant={unsaved ? 'primary' : 'ghost'} type="button" disabled={!begun || busy === 'open'} loading={busy === 'save'} onclick={save}>{t('alone.save')}</Button>
	</div>
	<input bind:this={picker} type="file" accept=".build" hidden onchange={chosen} />
</Panel>

<Dialog bind:open={asking} title={t('alone.lose')} confirmLabel={t('alone.lose.confirm')} danger onconfirm={() => next && open(next)}>
	<p>{t('alone.lose.body')}</p>
</Dialog>

<style>
	p {
		margin: 0;
	}
	.actions {
		display: grid;
		gap: var(--sp-2);
	}
</style>

<script lang="ts">
	import { Alert, Badge, Button, Dialog, Panel, RenameField } from '$lib/ds';
	import { Refused } from '$lib/instance';
	import type { AloneProps } from '$lib/plugins/plugin';
	import { onMount } from 'svelte';
	import { aloneFile, alonePieces, download, nameOf, openFile, seeAlone } from './file';
	import { parseRefused, type Refusal } from './protocol';
	import { t } from './words';

	// A build seen alone: opened from a file chosen, dropped on the page or
	// handed over by a world, or begun from nothing, and saved to a file of
	// its own. The file it came from is never written. What changes it is the
	// plugin's own layer, beside this. A space is a build that has a home: it
	// opens with its own file, is named here, and is saved there.
	let { seam, give, walks, walk, touch, handed, back, file, space }: AloneProps = $props();

	let name = $derived(space?.name ?? '');
	let naming = $state(false);
	const title = $derived(space ? name || t('space.unnamed') : t('alone.title'));

	/** Whether a build was opened here, or anything changed. */
	let begun = $state(false);
	/** Whether anything was changed since it was opened or saved, as the engine says it. */
	let changed = $state(false);
	/** Whether it came from a world and is in no file yet. */
	let fresh = $state(false);
	const unsaved = $derived(changed || fresh);
	// What went wrong is said here, whatever is in hand meanwhile.
	$effect(() => {
		if (failed || unkept) back();
	});
	const help = $derived(walks ? 'alone.walk' : begun ? 'alone.help' : space ? 'space.empty' : 'alone.empty');
	let busy = $state<'open' | 'save' | 'keep' | null>(null);
	let failed = $state<Refusal | 'unread' | null>(null);
	/** Why mundos did not take the space, in words; empty when it did. */
	let unkept = $state('');
	/** Why it can no longer be saved from here, in words: a file is its one way out, so it is said over all else. */
	let shut = $state('');
	let barred = $state(false);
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
			space?.stands();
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
			download(await aloneFile(seam), space && name ? `${name}.build` : nameOf(new Date()));
			// A copy on the disk is not the space.
			if (space) return void (fresh ||= unsaved);
			fresh = false;
		} catch (error) {
			failed = parseRefused({ reason: error instanceof Refused ? error.code : null }) ?? 'unread';
		} finally {
			busy = null;
		}
	}

	/** Saves the space where it is kept. */
	async function keep() {
		if (!space || busy || !begun) return;
		[busy, failed, unkept] = ['keep', null, ''];
		let filed = false;
		try {
			const pieces = await alonePieces(seam);
			// The engine has said all it holds; it is saved once mundos has it.
			fresh = true;
			try {
				await space.save(pieces);
				fresh = false;
			} catch (error) {
				const code = error instanceof Refused ? error.code : '';
				if (code === 'file') filed = true;
				else if (code === 'back') return;
				else if (!['changed', 'expired', 'not_found'].includes(code)) unkept = spaceRefused(code);
				else [shut, barred] = [spaceRefused(code), true];
			}
		} catch (error) {
			failed = parseRefused({ reason: error instanceof Refused ? error.code : null }) ?? 'unread';
		} finally {
			busy = null;
		}
		if (filed) await save();
	}

	async function rename(to: string) {
		const before = name;
		[name, unkept] = [to.trim(), ''];
		try {
			name = (await space?.rename(to)) ?? before;
		} catch (error) {
			[name, unkept] = [before, spaceRefused(error instanceof Refused ? error.code : '')];
		}
	}

	/** Why mundos refused, in words. */
	function spaceRefused(code: string): string {
		const known = ['changed', 'no_room', 'too_large', 'large_file', 'expired', 'not_found', 'long_name'] as const;
		return t(`space.refused.${known.find((k) => k === code) ?? 'unreachable'}`);
	}

	/** Opens a file, once losing what is not saved is agreed to. */
	function choose(from: Blob | undefined) {
		if (!from || busy || space) return;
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
		void (async () => {
			if (file) await open(file, !space);
			// One's own place is entered; a file is looked at.
			if (space) walk(true);
		})();
		return stop;
	});
</script>

<svelte:window
	ondragover={(event) => event.preventDefault()}
	ondropcapture={dropped}
	onkeydown={(event) => {
		if (!space || event.code !== 'KeyS' || !(event.ctrlKey || event.metaKey)) return;
		event.preventDefault();
		void keep();
	}}
	onbeforeunload={(event) => {
		if (unsaved) event.preventDefault();
	}}
/>

{#if !handed}
	<Panel {title} corner="top-right">
		{#snippet aside()}
			<span role="status">{#if unsaved}<Badge variant="solid">{t('alone.unsaved')}</Badge>{/if}</span>
		{/snippet}
		{#if space}
			{#if naming}
				<RenameField value={name} label={t('space.name')} placeholder={t('space.unnamed')} maxlength={80} onCommit={rename} onDone={() => (naming = false)} />
			{:else}
				<Button variant="ghost" type="button" onclick={() => (naming = true)}>{t(name ? 'space.rename' : 'space.give')}</Button>
			{/if}
		{/if}
		<p>{t(touch ? `${help}.touch` : help)}</p>
		{#if failed}<Alert variant="info">{t(failed === 'unread' ? 'alone.unread' : `refused.${failed}`)}</Alert>{/if}
		{#if unkept}<Alert variant="info">{unkept}</Alert>{/if}
		<div class="actions">
			{#if space}
				<Button variant={unsaved ? 'primary' : 'ghost'} type="button" disabled={!begun || !unsaved || busy === 'open'} loading={busy === 'keep'} onclick={keep}>{t('space.save')}</Button>
				<Button variant="ghost" type="button" disabled={!begun || busy === 'keep'} loading={busy === 'save'} onclick={save}>{t('space.file')}</Button>
				<a href={space.list}>{t('space.list')}</a>
			{:else}
			<Button variant="ghost" type="button" disabled={busy === 'save'} loading={busy === 'open'} onclick={() => picker?.click()}>{t('alone.choose')}</Button>
			<Button variant={unsaved ? 'primary' : 'ghost'} type="button" disabled={!begun || busy === 'open'} loading={busy === 'save'} onclick={save}>{t('alone.save')}</Button>
			{/if}
		</div>
	</Panel>
{/if}
<input bind:this={picker} type="file" accept=".build" hidden onchange={chosen} />

<Dialog bind:open={asking} title={t('alone.lose')} confirmLabel={t('alone.lose.confirm')} danger onconfirm={() => next && open(next)}>
	<p>{t('alone.lose.body')}</p>
</Dialog>

<Dialog bind:open={barred} title={t('space.unkept')} confirmLabel={t('space.file')} onconfirm={save}>
	<p>{shut}</p>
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

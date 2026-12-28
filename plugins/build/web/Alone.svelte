<script lang="ts">
	import { Alert, Badge, Bar, Button, Dialog, IconButton, Menu, RenameField } from '$lib/ds';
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
	// opens with its own file, is named here, and is saved there. It is the
	// page's bar, and under it what went wrong and how to begin.
	let { seam, give, walk, touch, file, space }: AloneProps = $props();

	let name = $derived(space?.name ?? '');
	let naming = $state(false);
	const title = $derived(space ? name || t('space.unnamed') : t('alone.title'));

	/** Whether a build was opened here, or anything changed. */
	let begun = $state(false);
	/** Whether anything was changed since it was opened or saved, as the engine says it. */
	let changed = $state(false);
	/** Whether it came from a world and is in no file yet. */
	let fresh = $state(false);
	/** Seen in another light than it is kept in: that is saved with it. */
	const relit = $derived(begun && space !== null && space.relit);
	const unsaved = $derived(changed || fresh || relit);
	const hint = $derived(space ? 'space.empty' : 'alone.empty');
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
			// Opened in a space, a file is not the space until it is saved.
			[begun, fresh] = [true, handed || (space !== null && from !== file)];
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
		if (!from || busy) return;
		// What it takes the place of is asked about: work not saved, or a whole space.
		if (!unsaved && !(space && begun)) return void open(from);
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

<Bar label={title}>
	{#if space}
		<IconButton icon="chevron-left" label={t('space.list')} href={space.list} />
		{#if naming}
			<RenameField value={name} label={t('space.name')} placeholder={t('space.unnamed')} maxlength={80} onCommit={rename} onDone={() => (naming = false)} />
		{:else}
			<button type="button" class="name" data-name title={t(name ? 'space.rename' : 'space.give')} onclick={() => (naming = true)}>{title}</button>
		{/if}
	{:else}
		<span data-name>{title}</span>
	{/if}
	<span class="state" role="status">
		{#if unsaved}<Badge variant="solid">{t('alone.unsaved')}</Badge>{:else if space && begun}{t('space.saved')}{/if}
	</span>
	{#if space}
		<Button type="button" disabled={!begun || !unsaved || busy === 'open'} loading={busy === 'keep'} onclick={keep}>{t('space.save')}</Button>
		<Menu
			label={t('space.more')}
			items={[
				{ label: t('space.file'), disabled: !begun || busy !== null, onselect: save },
				{ label: t('alone.choose'), disabled: busy !== null, onselect: () => picker?.click() },
				{ label: t('space.list'), href: space.list }
			]}
		/>
	{:else}
		<Button type="button" disabled={!begun || busy === 'open'} loading={busy === 'save'} onclick={save}>{t('space.save')}</Button>
		<Menu label={t('space.more')} items={[{ label: t('alone.choose'), disabled: busy !== null, onselect: () => picker?.click() }]} />
	{/if}
</Bar>
{#if failed}<div class="said"><Alert variant="info">{t(failed === 'unread' ? 'alone.unread' : `refused.${failed}`)}</Alert></div>{/if}
{#if unkept}<div class="said"><Alert variant="info">{unkept}</Alert></div>{/if}
{#if !begun && busy !== 'open'}<p class="said">{t(touch ? `${hint}.touch` : hint)}</p>{/if}
<input bind:this={picker} type="file" accept=".build" hidden onchange={chosen} />

<Dialog bind:open={asking} title={t('alone.lose')} confirmLabel={t(unsaved ? 'alone.lose.confirm' : 'alone.replace.confirm')} danger={unsaved} onconfirm={() => next && open(next)}>
	{#if unsaved}<p>{t('alone.lose.body')}</p>{/if}
	{#if space}<p>{t('alone.replace.body')}</p>{/if}
</Dialog>

<Dialog bind:open={barred} title={t('space.unkept')} confirmLabel={t('space.file')} onconfirm={save}>
	<p>{shut}</p>
</Dialog>

<style>
	p {
		margin: 0;
	}
	.name {
		min-height: inherit;
		padding: 0;
		border: none;
		background: none;
		color: var(--text);
		font: inherit;
		cursor: text;
	}
	.name:hover {
		text-decoration: underline;
	}
	.name:focus-visible {
		outline: var(--bw) solid var(--focus);
		outline-offset: calc(-1 * var(--sp-1));
	}
	.state {
		color: var(--text-muted);
	}
	/* What the bar has to say in full, under it. */
	.said {
		box-sizing: border-box;
		max-width: var(--measure);
		background: var(--bg-overlay);
	}
	p.said {
		padding: var(--sp-2) var(--sp-3);
	}
</style>

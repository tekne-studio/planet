<script lang="ts">
	import { Alert, Badge, Bar, Button, Dialog, IconButton, Menu, RenameField } from '$lib/ds';
	import { n } from '$lib/i18n';
	import { Refused } from '$lib/instance';
	import type { AloneProps, SpaceBefore } from '$lib/plugins/plugin';
	import { onDestroy, onMount, untrack } from 'svelte';
	import Before from './Before.svelte';
	import { aloneFile, alonePieces, download, nameOf, openFile, seeAlone } from './file';
	import { parseRefused, type Refusal } from './protocol';
	import { Saver, type Standing } from './saver';
	import { t } from './words';

	// A build seen alone: opened from a file chosen, dropped on the page or
	// handed over by a world, or begun from nothing, and saved to a file of
	// its own. The file it came from is never written. What changes it is the
	// plugin's own layer, beside this. A space is a build that has a home: it
	// opens with its own file, is named here, and saves itself there. It is the
	// page's bar, and under it what went wrong and how to begin.
	let { seam, give, walk, touch, file, space }: AloneProps = $props();

	let name = $derived(space?.name ?? '');
	let naming = $state(false);
	const title = $derived(space ? name || t('space.unnamed') : t('alone.title'));

	/** Whether a build was opened here, or anything changed. */
	let begun = $state(false);
	/** Whether anything was changed since it was opened or written to a file, as the engine says it. */
	let changed = $state(false);
	/** Whether it came from a world and is in no file yet. */
	let fresh = $state(false);
	/** Where the space stands: it saves itself. */
	let standing = $state.raw<Standing>({ is: 'kept' });
	/** Bytes of files on their way with the save, 0 for none. */
	let sending = $state(0);
	const unsaved = $derived(space ? standing.is !== 'kept' : changed || fresh);
	const hint = $derived(space ? 'space.empty' : 'alone.empty');
	let busy = $state<'open' | 'save' | null>(null);
	let failed = $state<Refusal | 'unread' | null>(null);
	/** Why mundos did not take a name, or give what was asked, in words; empty when it did. */
	let unmet = $state('');
	/** Why the space is out of this page's reach, and whether that is being said: over all else, with the ways out. */
	let bar = $state('');
	let barred = $state(false);
	/** Whether what to do of another page's save is being asked. */
	let meeting = $state(false);
	let looking = $state(false);
	let picker = $state<HTMLInputElement>();
	/** The file to open once losing what is not saved is agreed to. */
	let next = $state.raw<Blob>();
	let asking = $state(false);

	/** The refusals that say there is no room, which a click answers by what leaves for it. */
	const FULL = ['full', 'back', 'no_room', 'too_many'];
	const why = $derived('why' in standing ? standing.why : '');
	const full = $derived(standing.is === 'refused' && FULL.includes(why));

	/** The change it stands at, as the engine last said; how many builds were opened, since each counts its changes anew. */
	let at = 0;
	let opened = 0;
	const markOf = (change: number, light = space?.light) => `${opened}.${change}.${light}`;

	const saver = new Saver(async (asked) => {
		if (!space) return '';
		const light = space.light;
		const pieces = await alonePieces(seam);
		await space.save(pieces, asked, (left) => (sending = left));
		return markOf(pieces.at ?? at, light);
	}, stand);
	onDestroy(() => saver.stop());

	function stand(now: Standing) {
		standing = now;
		if (now.is === 'held' && now.why !== 'changed') bars(now.why);
		// a person who asked for a file in the place of a save is given it
		if (now.is === 'refused' && now.why === 'file') void save();
	}

	const bars = (code: string) => ([bar, barred] = [code, true]);

	/** Something may have changed, or another light is seen: what stands is told. */
	function told() {
		if (!space || busy === 'open') return;
		if (begun) saver.changed(markOf(at));
		else saver.opened(markOf(at));
	}
	$effect(() => {
		void space?.light;
		untrack(told);
	});

	/** Opens a build. One that is the space's `own`, as it is kept, has nothing to save. */
	async function open(from: Blob, own = false) {
		if (busy) return;
		[busy, failed, unmet] = ['open', null, ''];
		try {
			const { along } = await openFile(seam, from);
			for (const [name, held] of along) give(name, held);
			await seeAlone(seam, own);
			opened++;
			[begun, fresh] = [true, !own && !space && from === file];
			if (own) saver.opened(markOf(at));
			space?.stands();
		} catch (error) {
			failed = parseRefused({ reason: error instanceof Refused ? error.code : 'damaged' }) ?? 'damaged';
		} finally {
			busy = null;
			told();
		}
	}

	async function save() {
		if (busy) return;
		[busy, failed] = ['save', null];
		try {
			download(await aloneFile(seam), space && name ? `${name}.build` : nameOf(new Date()));
			fresh = false;
		} catch (error) {
			failed = parseRefused({ reason: error instanceof Refused ? error.code : null }) ?? 'unread';
		} finally {
			busy = null;
		}
	}

	async function rename(to: string) {
		const before = name;
		[name, unmet] = [to.trim(), ''];
		try {
			name = (await space?.rename(to)) ?? before;
		} catch (error) {
			const code = codeOf(error);
			[name, unmet] = [before, code === 'back' || code === 'file' ? '' : refusedBy(code)];
			if (code === 'file') await save();
		}
	}

	const codeOf = (error: unknown) => (error instanceof Refused ? error.code : '');

	/** Why mundos refused, in words. */
	function spaceRefused(code: string): string {
		const known = ['no_room', 'bucket_full', 'too_large', 'large_file', 'not_found', 'long_name'] as const;
		return t(`space.refused.${known.find((k) => k === code) ?? 'unreachable'}`);
	}

	/** The same, but for a page open too long, which is said with the way on. */
	function refusedBy(code: string): string {
		if (code !== 'expired') return spaceRefused(code);
		bars(code);
		return '';
	}

	/** Goes on from this page, once mundos lets it: what waited is saved, and what was saved elsewhere is seen. */
	async function goOn() {
		if (!(await space?.renew())) return;
		if (standing.is === 'held') await saver.resume();
		else await look();
	}

	/** Why the space did not take what stands, in words: a build that cannot be written says so in its own. */
	const refusal = $derived.by(() => {
		if (standing.is !== 'refused' || full || why === 'file') return '';
		const own = parseRefused({ reason: why });
		return own ? t(`refused.${own}`) : spaceRefused(why);
	});

	/** The space as it was kept elsewhere meanwhile, opened where one stands when nothing here waits to be saved. */
	async function look() {
		if (!space || !saver.done || busy || asking || looking || barred) return;
		const theirs = await space.elsewhere().catch((error) => (codeOf(error) === 'expired' && bars('expired'), null));
		if (!theirs || !saver.done || busy) return;
		theirs.take();
		await open(theirs.file, true);
	}

	/** Opens what was saved elsewhere, in the place of what is here. */
	async function openTheirs() {
		meeting = false;
		try {
			const theirs = await space?.elsewhere();
			if (!theirs) return void saver.resume();
			theirs.take();
			await open(theirs.file, true);
		} catch (error) {
			unmet = refusedBy(codeOf(error));
		}
	}

	/** Goes on with what is here: what was saved elsewhere is set aside. */
	async function keepMine() {
		meeting = false;
		try {
			await space?.overtake();
			await saver.resume();
		} catch (error) {
			unmet = refusedBy(codeOf(error));
		}
	}

	/** Goes back to what the space was, once what it is now is kept. */
	async function back(was: SpaceBefore) {
		if (!space || !(await saver.now(true))) return;
		unmet = '';
		try {
			const build = await space.back(was.id);
			if (build) await open(build, true);
		} catch (error) {
			unmet = refusedBy(codeOf(error));
		}
	}

	/** Opens a file, once losing what is not saved is agreed to. */
	async function choose(from: Blob | undefined) {
		if (!from || busy) return;
		// What it takes the place of is asked about: work not saved, or a whole space.
		if (space) await saver.now();
		if (!unsaved && !(space && begun)) return void open(from);
		[next, asking] = [from, true];
	}

	function replace() {
		if (!next) return;
		// The file is a session of its own: the space as it is stays set aside.
		space?.anew();
		return open(next);
	}

	function chosen() {
		const from = picker?.files?.[0];
		// The same file chosen again is a change too.
		if (picker) picker.value = '';
		void choose(from);
	}

	/** Takes a build dropped anywhere before another plugin hears of it. */
	function dropped(event: DragEvent) {
		const file = event.dataTransfer?.files[0];
		if (!file?.name.endsWith('.build')) return;
		event.preventDefault();
		void choose(file);
	}

	/** The page is being left: what is not saved goes with it where it may, and the browser asks where it may not. */
	function leaving(event: BeforeUnloadEvent) {
		if (!unsaved) return;
		if (space) {
			const goes = space.parting && standing.is === 'saving' && !saver.under;
			void saver.now();
			if (goes) return;
		}
		event.preventDefault();
	}

	onMount(() => {
		const stop = seam.listen((kind, event) => {
			if (kind !== 'unsaved') return;
			changed = event.on === true;
			begun ||= changed;
			at = Number(event.at);
			told();
		});
		void (async () => {
			if (file) await open(file, space !== null);
			// One's own place is entered; a file is looked at.
			if (space) walk(true);
		})();
		return stop;
	});
</script>

<svelte:document
	onvisibilitychange={() => {
		if (document.hidden) void saver.now();
		else void look();
	}}
/>

<svelte:window
	ondragover={(event) => event.preventDefault()}
	ondropcapture={dropped}
	onfocus={look}
	ononline={() => void saver.now()}
	onkeydown={(event) => {
		if (!space || event.code !== 'KeyS' || !(event.ctrlKey || event.metaKey)) return;
		event.preventDefault();
		void saver.now(true);
	}}
	onbeforeunload={leaving}
/>

<Bar label={title}>
	{#if space}
		<IconButton icon="chevron-left" label={t('space.list')} href={space.list} />
		{#if naming}
			<RenameField value={name} label={t('space.name')} placeholder={t('space.unnamed')} maxlength={80} onCommit={rename} onDone={() => (naming = false)} />
		{:else}
			<button type="button" class="name" data-name title={t(name ? 'space.rename' : 'space.give')} onclick={() => (naming = true)}>{title}</button>
		{/if}
		<span class="state" role="status">
			{#if standing.is === 'saving'}
				{sending ? t('space.sending', { mb: n(Math.max(0.1, Math.round(sending / 1e5) / 10)) }) : t('space.saving')}
			{:else if standing.is === 'kept'}
				{#if begun}{t('space.saved')}{/if}
			{:else}
				{t(standing.is === 'unheard' ? 'space.unheard' : full ? 'space.full' : why === 'changed' ? 'space.elsewhere' : 'space.not')}
			{/if}
		</span>
		{#if standing.is === 'held'}
			<Button type="button" onclick={() => (why === 'changed' ? (meeting = true) : bars(why))}>{t('space.solve')}</Button>
		{:else if full}
			<Button type="button" onclick={() => saver.now(true)}>{t('space.solve')}</Button>
		{:else if standing.is === 'unheard' || standing.is === 'refused'}
			<Button type="button" onclick={() => saver.now(true)}>{t('space.try')}</Button>
		{/if}
		<Menu
			label={t('space.more')}
			items={[
				{ label: t('space.before'), disabled: busy !== null, onselect: () => (looking = true) },
				{ label: t('space.file'), disabled: !begun || busy !== null, onselect: save },
				{ label: t('alone.choose'), disabled: busy !== null, onselect: () => picker?.click() },
				{ label: t('space.list'), href: space.list }
			]}
		/>
	{:else}
		<span data-name>{title}</span>
		<span class="state" role="status">{#if unsaved}<Badge variant="solid">{t('alone.unsaved')}</Badge>{/if}</span>
		<Button type="button" disabled={!begun || busy === 'open'} loading={busy === 'save'} onclick={save}>{t('space.save')}</Button>
		<Menu label={t('space.more')} items={[{ label: t('alone.choose'), disabled: busy !== null, onselect: () => picker?.click() }]} />
	{/if}
</Bar>
{#if failed}<div class="said"><Alert variant="info">{t(failed === 'unread' ? 'alone.unread' : `refused.${failed}`)}</Alert></div>{/if}
{#if unmet || refusal}<div class="said"><Alert variant="info">{unmet || refusal}</Alert></div>{/if}
{#if !begun && busy !== 'open'}<p class="said">{t(touch ? `${hint}.touch` : hint)}</p>{/if}
<input bind:this={picker} type="file" accept=".build" hidden onchange={chosen} />

<Dialog bind:open={asking} title={t('alone.lose')} confirmLabel={t(unsaved ? 'alone.lose.confirm' : 'alone.replace.confirm')} danger={unsaved} onconfirm={replace}>
	{#if unsaved}<p>{t('alone.lose.body')}</p>{/if}
	{#if space}<p>{t('alone.replace.body')}</p>{/if}
</Dialog>

{#if bar === 'expired'}
	<Dialog bind:open={barred} title={t('space.long')} confirmLabel={t('space.go.on')} onconfirm={goOn}>
		<p>{t(standing.is === 'kept' ? 'space.long.kept' : 'space.long.owed')}</p>
		<Button type="button" variant="ghost" disabled={!begun} onclick={save}>{t('space.file')}</Button>
	</Dialog>
{:else}
	<Dialog bind:open={barred} title={t('space.unkept')} confirmLabel={t('space.file')} onconfirm={save}>
		<p>{spaceRefused(bar)}</p>
	</Dialog>
{/if}

<Dialog bind:open={meeting} title={t('space.elsewhere')}>
	<p>{t('space.elsewhere.body')}</p>
	<div class="ways">
		<Button type="button" onclick={keepMine}>{t('space.elsewhere.mine')}</Button>
		<p>{t('space.elsewhere.mine.note')}</p>
		<Button type="button" variant="danger" onclick={openTheirs}>{t('space.elsewhere.theirs')}</Button>
		<p>{t('space.elsewhere.theirs.note')}</p>
		<Button type="button" variant="ghost" onclick={save}>{t('space.file')}</Button>
	</div>
</Dialog>

{#if space}<Before bind:open={looking} read={() => space.before()} onpick={back} />{/if}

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
	/* Each way, and under it what becomes of the other. */
	.ways {
		display: grid;
		gap: var(--sp-2);
	}
	.ways p + :global(button) {
		margin-top: var(--sp-3);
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

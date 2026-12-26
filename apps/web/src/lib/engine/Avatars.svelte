<script lang="ts">
	import { onMount, tick } from 'svelte';
	import { page } from '$app/state';
	import { nameOf, offered, pictureOf } from '$lib/avatar';
	import { hello, readView, viewAddress, type Chosen } from '$lib/avatar-view';
	import { Alert, Dialog, Spinner } from '$lib/ds';
	import { theme } from '$lib/ds/theme.svelte';
	import { t } from '$lib/i18n';

	// Where a person chooses what they wear, from inside the world. When the
	// world names a view (`$lib/avatar-view`), it is framed here and says
	// what was chosen; with none, or one that does not answer, the version's
	// own avatars are offered. The frame lives as long as the dialog: closed,
	// nothing of it runs.
	interface Props {
		/** The view's address, as the world says it. Empty for none. */
		view: string;
		/** What the person may do in the view. Null for a visitor. */
		token: string | null;
		/** The asset reference worn. */
		current: string;
		onchoose: (chosen: Chosen) => void;
		onclose: () => void;
		/** The view's token ran out: the person is to enter again. */
		onexpired: () => void;
	}

	let { view, token, current, onchoose, onclose, onexpired }: Props = $props();

	/** How long a view has to say it is there. */
	const READY_MS = 15_000;

	let open = $state(true);
	$effect(() => {
		if (!open) onclose();
	});

	// svelte-ignore state_referenced_locally
	const address = viewAddress(view, location.host, page.data.locale, theme.value);
	let frame: HTMLIFrameElement | undefined = $state();
	let phase = $state<'waiting' | 'framed' | 'failed' | 'none'>(address ? 'waiting' : 'none');
	const framed = $derived(phase === 'waiting' || phase === 'framed');

	/** The version's own, asked for once they are to be shown. */
	let offer = $state.raw<string[] | null>(null);
	$effect(() => {
		if (!framed && !offer) offered().then((paths) => (offer = paths));
	});

	onMount(() => {
		if (!address) return;
		const late = setTimeout(() => {
			if (phase === 'waiting') phase = 'failed';
		}, READY_MS);
		return () => clearTimeout(late);
	});

	function hear(event: MessageEvent) {
		if (!address || !frame?.contentWindow || event.source !== frame.contentWindow || event.origin !== address.origin) return;
		const said = readView(event.data);
		if (said?.type === 'ready') {
			frame.contentWindow.postMessage(hello(token, current), address.origin);
			phase = 'framed';
			// Hidden, it takes no focus: it is shown first.
			void tick().then(() => frame?.focus());
		} else if (said?.type === 'chosen') onchoose({ avatar: said.avatar, proof: said.proof });
		else if (said?.type === 'close') {
			if (said.reason === 'expired') onexpired();
			else open = false;
		}
	}

	function pick(avatar: string) {
		onchoose({ avatar, proof: '' });
		open = false;
	}
</script>

<svelte:window onmessage={hear} />

<Dialog bind:open title={t('engine.avatars')} large flush={framed}>
	{#if framed && address}
		<div class="view">
			{#if phase === 'waiting'}
				<div class="wait"><Spinner label={t('common.loading')} /></div>
			{/if}
			<iframe bind:this={frame} class:shown={phase === 'framed'} src={address.href} title={t('engine.avatars')}></iframe>
		</div>
	{:else}
		{#if phase === 'failed'}
			<Alert title={t('engine.avatars.failed.title')}>{t('engine.avatars.failed.body')}</Alert>
		{/if}
		{#if offer}
			<ul class="offer">
				{#each offer as path (path)}
					<li>
						<button type="button" aria-pressed={path === current} onclick={() => pick(path)}>
							<img src={pictureOf(path)} alt="" />
							<span>{nameOf(path)}</span>
						</button>
					</li>
				{:else}
					<li>{t('engine.avatars.none')}</li>
				{/each}
			</ul>
		{:else}
			<Spinner label={t('common.loading')} />
		{/if}
	{/if}
</Dialog>

<style>
	.view {
		position: relative;
		flex: 1;
	}
	.wait {
		position: absolute;
		inset: 0;
		display: grid;
		place-items: center;
	}
	iframe {
		position: absolute;
		inset: 0;
		width: 100%;
		height: 100%;
		border: none;
		visibility: hidden;
	}
	.shown {
		visibility: visible;
	}
	.offer {
		display: grid;
		grid-template-columns: repeat(auto-fill, minmax(calc(2 * var(--thumb-h)), 1fr));
		gap: var(--sp-3);
	}
	button {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: var(--sp-2);
		width: 100%;
		padding: var(--sp-2);
		border: var(--bw) solid var(--border);
		background: var(--bg-inset);
		color: var(--text);
		cursor: pointer;
	}
	button:hover,
	button[aria-pressed='true'] {
		border-color: var(--border-strong);
	}
	button[aria-pressed='true'] {
		background: var(--action);
		color: var(--action-text);
	}
	img {
		width: 100%;
		aspect-ratio: 1;
		object-fit: contain;
	}
</style>

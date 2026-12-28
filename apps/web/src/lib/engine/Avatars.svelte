<script lang="ts">
	import { page } from '$app/state';
	import { nameOf, offered, pictureOf } from '$lib/avatar';
	import { hello, readView, type Chosen } from '$lib/avatar-view';
	import { Alert, Dialog, Spinner } from '$lib/ds';
	import { theme } from '$lib/ds/theme.svelte';
	import { viewAddress } from '$lib/framed';
	import { t } from '$lib/i18n';
	import Framed from './Framed.svelte';

	// Where a person chooses what they wear, from inside the world. When the
	// world names a view (`$lib/avatar-view`), it is framed here and says
	// what was chosen; with none, or one that does not answer, the version's
	// own avatars are offered.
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

	let open = $state(true);
	$effect(() => {
		if (!open) onclose();
	});

	// svelte-ignore state_referenced_locally
	const address = viewAddress(view, location.host, page.data.locale, theme.value);
	/** Whether the view did not say it is there. */
	let silent = $state(false);
	const framed = $derived(address !== null && !silent);

	/** The version's own, asked for once they are to be shown. */
	let offer = $state.raw<string[] | null>(null);
	$effect(() => {
		if (!framed && !offer) offered().then((paths) => (offer = paths));
	});

	function hear(data: unknown) {
		const said = readView(data);
		if (said?.type === 'chosen') onchoose({ avatar: said.avatar, proof: said.proof });
		else if (said?.reason === 'expired') onexpired();
		else if (said) open = false;
	}

	function pick(avatar: string) {
		onchoose({ avatar, proof: '' });
		open = false;
	}
</script>

<Dialog bind:open title={t('engine.avatars')} large side flush={framed}>
	{#if framed && address}
		<Framed {address} title={t('engine.avatars')} hello={() => hello(token, current)} onsay={hear} onsilent={() => (silent = true)} />
	{:else}
		{#if silent}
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

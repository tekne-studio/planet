<script lang="ts">
	import { page } from '$app/state';
	import { Alert, Dialog } from '$lib/ds';
	import { theme } from '$lib/ds/theme.svelte';
	import { viewAddress, WAITS, type Fit } from '$lib/framed';
	import { t } from '$lib/i18n';
	import type { Brought, Keeping } from '$lib/plugins/plugin';
	import { helloSpaces, readSpaces } from '$lib/spaces-view';
	import Framed from './Framed.svelte';

	// Where a person brings a space of their own from, inside the world, or
	// keeps what is built there as one: the view the world names is framed
	// here, and hands over the one chosen, or is handed the build.
	interface Props {
		/** The view's address, as the world says it. */
		view: string;
		/** What reads the person's spaces there. */
		token: string;
		/** The latest format of build that can be brought. */
		format: number;
		/** The build to be kept, and null where one is to be brought. */
		keep: Keeping | null;
		/** Who was keeping it before they entered again, as the view named them; null for one asked for now. */
		began: string | null;
		/** The one chosen, `file` for a file in place of one kept, or null for a dialog left. */
		onleave: (from: Brought | 'file' | null) => void;
		/** The view's token ran out: the person is to enter again. `who` is the view's mark of them. */
		onexpired: (who: string) => void;
	}

	let { view, token, format, keep, began, onleave, onexpired }: Props = $props();

	let open = $state(true);
	let silent = $state(false);
	let fit = $state.raw<Fit | null>(WAITS);
	$effect(() => {
		if (!open) onleave(null);
	});

	// svelte-ignore state_referenced_locally
	const address = viewAddress(view, location.host, page.data.locale, theme.value);
	const framed = $derived(address !== null && !silent);

	function hear(data: unknown) {
		const said = readSpaces(data);
		if (said?.type === 'chosen') onleave({ name: said.name, file: said.file });
		else if (said?.reason === 'file') onleave('file');
		else if (said?.reason === 'expired') onexpired(said.who);
		else if (said) open = false;
	}
</script>

<Dialog bind:open title={t('engine.spaces')} large={framed} flush={framed} {fit}>
	{#if framed && address}
		<Framed {address} bind:fit title={t('engine.spaces')} hello={() => helloSpaces(token, format, keep, began)} onsay={hear} onsilent={() => (silent = true)} />
	{:else}
		<Alert title={t('engine.spaces.failed.title')}>{t('engine.spaces.failed.body')}</Alert>
	{/if}
</Dialog>

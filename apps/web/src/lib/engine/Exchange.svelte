<script lang="ts">
	import { page } from '$app/state';
	import { Alert, Dialog } from '$lib/ds';
	import { theme } from '$lib/ds/theme.svelte';
	import { exchangeView, helloExchange, readExchange } from '$lib/exchange-view';
	import { viewAddress } from '$lib/framed';
	import { t } from '$lib/i18n';
	import type { Choice, Space } from '$lib/space';
	import Framed from './Framed.svelte';

	// Asks which space leaves for the one being saved: the view is mundos's,
	// framed here. Left by its corner or by Esc, it is back to building.
	interface Props {
		space: Space;
		/** What mundos answered the save. */
		full: object;
		onchoose: (choice: Choice) => void;
	}

	let { space, full, onchoose }: Props = $props();

	let open = $state(true);
	let silent = $state(false);
	$effect(() => {
		if (!open) onchoose('back');
	});

	// svelte-ignore state_referenced_locally
	const address = viewAddress(exchangeView(space.mundos), location.host, page.data.locale, theme.value);

	function hear(data: unknown) {
		const choice = readExchange(data);
		if (choice) onchoose(choice);
	}
</script>

<Dialog bind:open title={t('alone.exchange')} large flush={!silent && address !== null}>
	{#if address && !silent}
		<Framed {address} title={t('alone.exchange')} hello={() => helloExchange(space.pass, full)} onsay={hear} onsilent={() => (silent = true)} />
	{:else}
		<Alert title={t('alone.exchange.failed.title')}>{t('alone.exchange.failed.body')}</Alert>
	{/if}
</Dialog>

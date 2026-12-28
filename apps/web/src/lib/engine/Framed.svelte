<script lang="ts">
	import { onMount, tick } from 'svelte';
	import { Spinner } from '$lib/ds';
	import { saidBy } from '$lib/framed';
	import { t } from '$lib/i18n';

	// A view of another origin in a dialog of the world's (`$lib/framed`): it
	// waits for the view to say it is there, answers it, and hands on what it
	// says from then on. It lives as long as the dialog: closed, nothing of it
	// runs.
	interface Props {
		address: URL;
		title: string;
		/** What the view is told once it is ready: what it may do in the person's name, and what it needs to know. */
		hello: () => object;
		/** A message of the view's, from its own window and origin. */
		onsay: (data: unknown) => void;
		/** The view did not say it is there. */
		onsilent: () => void;
	}

	let { address, title, hello, onsay, onsilent }: Props = $props();

	/** How long a view has to say it is there. */
	const READY_MS = 15_000;

	let frame: HTMLIFrameElement | undefined = $state();
	let ready = $state(false);

	onMount(() => {
		const late = setTimeout(() => {
			if (!ready) onsilent();
		}, READY_MS);
		return () => clearTimeout(late);
	});

	function hear(event: MessageEvent) {
		if (!frame?.contentWindow || event.source !== frame.contentWindow || event.origin !== address.origin) return;
		if (saidBy(event.data)?.type !== 'ready') return onsay(event.data);
		frame.contentWindow.postMessage(hello(), address.origin);
		ready = true;
		// Hidden, it takes no focus: it is shown first.
		void tick().then(() => frame?.focus());
	}
</script>

<svelte:window onmessage={hear} />

<div class="view">
	{#if !ready}
		<div class="wait"><Spinner label={t('common.loading')} /></div>
	{/if}
	<iframe bind:this={frame} class:shown={ready} src={address.href} {title}></iframe>
</div>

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
</style>

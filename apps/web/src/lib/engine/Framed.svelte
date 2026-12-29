<script lang="ts">
	import { onMount, tick } from 'svelte';
	import { Spinner } from '$lib/ds';
	import { fitOf, saidBy, type Fit } from '$lib/framed';
	import { t } from '$lib/i18n';

	// A view of another origin in a dialog of the world's (`$lib/framed`): it
	// waits for the view to say it is there, answers it, and hands on what it
	// says from then on. What the view says of its size is the dialog's to take
	// (`fit`); one that is ready and said none is given the dialog's own. It
	// lives as long as the dialog: closed, nothing of it
	// runs.
	interface Props {
		address: URL;
		title: string;
		/** How much the view needs, as it last said; null for one that says none. */
		fit?: Fit | null;
		/** What the view is told once it is ready, of what it said then: what it may do in the person's name, and what it needs to know. */
		hello: (ready: unknown) => object | Promise<object>;
		/** A message of the view's, from its own window and origin; `answer` says one back. */
		onsay: (data: unknown, answer: (message: object) => void) => void;
		/** The view did not say it is there. */
		onsilent: () => void;
	}

	let { address, title, fit = $bindable(null), hello, onsay, onsilent }: Props = $props();

	/** How long a view has to say it is there. */
	const READY_MS = 15_000;

	let frame: HTMLIFrameElement | undefined = $state();
	let ready = $state(false);
	/** Whether the view said it is there: what it is told may take longer to make ready. */
	let heard = false;
	/** Whether the view says its size: it does before it is ready. */
	let fits = false;

	onMount(() => {
		const late = setTimeout(() => {
			if (!heard) onsilent();
		}, READY_MS);
		return () => clearTimeout(late);
	});

	const say = (message: object) => frame?.contentWindow?.postMessage(message, address.origin);

	async function hear(event: MessageEvent) {
		if (!frame?.contentWindow || event.source !== frame.contentWindow || event.origin !== address.origin) return;
		const said = saidBy(event.data);
		const asked = said && fitOf(said);
		if (asked) return void ([fit, fits] = [asked, true]);
		if (said?.type !== 'ready') return onsay(event.data, say);
		if (!fits) fit = null;
		heard = true;
		say(await hello(event.data));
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
	/* Laid out at the size the dialog is going to, so nothing in it moves while the dialog eases there. */
	iframe {
		position: absolute;
		top: 0;
		left: 50%;
		translate: -50%;
		width: var(--frame-w);
		height: var(--frame-h);
		border: none;
		visibility: hidden;
	}
	.shown {
		visibility: visible;
	}
</style>

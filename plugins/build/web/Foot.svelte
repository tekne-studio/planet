<script lang="ts">
	import { Bar, Button, IconButton, Toast } from '$lib/ds';
	import { t as core } from '$lib/i18n';
	import type { Follow } from './following';
	import type { Tried } from './protocol';
	import { t } from './words';

	// Over the foot of the world, whatever panel is open: a build placed is
	// walked through, and confirmed or adjusted; and the files of one that was
	// confirmed are counted as they come. What did not come is said, with the
	// way on, until it is sent or let go.
	interface Props {
		tried: Tried | null;
		follow: Follow | null;
		/** Whether the link to the world dropped. */
		dropped: boolean;
		onkeep: () => void;
		onadjust: () => void;
		/** Sends again what did not come. */
		onagain: () => void;
		/** Lets go of what did not come. */
		ondismiss: () => void;
	}

	let { tried, follow, dropped, onkeep, onadjust, onagain, ondismiss }: Props = $props();

	const lack = $derived(follow ? follow.count - follow.come : 0);

	/** This page carries the files: closed while some may still go, they are lost, so the browser asks. */
	function leaving(event: BeforeUnloadEvent) {
		if (follow?.again) event.preventDefault();
	}
</script>

<svelte:window onbeforeunload={leaving} />

{#if tried || follow}
	<div class="foot">
		{#if follow?.stopped}
			<Toast>
				{t(lack === 1 ? 'follow.lack.one' : 'follow.lack', { n: String(lack) })}
				{#snippet actions()}
					{#if follow.again}<Button variant="ghost" type="button" onclick={onagain}>{t('follow.again')}</Button>{/if}
					<IconButton icon="x" label={core('common.close')} onclick={ondismiss} />
				{/snippet}
			</Toast>
		{:else if follow}
			<Toast busy>{t('follow.coming', { come: String(follow.come), count: String(follow.count) })}</Toast>
		{/if}
		{#if tried}
			<Bar label={t('try.title')}>
				<Button type="button" disabled={dropped} onclick={onkeep}>{t('try.keep')}</Button>
				{#if tried.adjusts}
					<Button variant="ghost" type="button" disabled={dropped} onclick={onadjust}>{t('try.adjust')}</Button>
				{/if}
			</Bar>
		{/if}
	</div>
{/if}

<style>
	/* Over the row at the foot of the world, and short of the sides. */
	.foot {
		position: absolute;
		bottom: calc(var(--sp-5) + var(--control-h) + 2 * var(--sp-4));
		left: 50%;
		z-index: var(--z-panel);
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: var(--sp-2);
		width: max-content;
		max-width: calc(100% - 2 * var(--sp-4));
		translate: -50%;
	}
</style>

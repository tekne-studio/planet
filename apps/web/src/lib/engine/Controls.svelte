<script lang="ts">
	import { t } from '$lib/i18n';
	import { PRESSES, held, said, type Control } from './controls';
	import { keysNamed } from './keys';

	// The keys while the controls are lent: a row at the top of the world,
	// clear of the prompt's card and the bars below, each control the
	// holder reads, its keys, the first hand's of the console's
	// (`keysNamed`), and what it presses, in the holder's words (`said`),
	// with what holding it does when the holder gives it something
	// (`held`). Leaving is always the last. A game that stopped under the
	// person's keys says so in their place: the keys press nothing until
	// they leave, Esc on a keyboard, the pad's own on a touch screen.
	interface Props {
		/** What the holder is pressed by, each said once: none while stopped. */
		controls?: readonly Control[];
		/** Reads a key of the holder's words; a key it lacks comes back as it went. */
		words?: (key: string) => string;
		/** Whether the game stopped while played. */
		stopped?: boolean;
		/** Whether the screen is touched, its pad holding the way to leave. */
		touch?: boolean;
	}

	let { controls = [], words, stopped = false, touch = false }: Props = $props();
</script>

<ul class="controls" aria-label={t('engine.controls')}>
	{#if stopped}
		<li>{t('engine.controls.stopped')}</li>
	{:else}
		{#each controls as control (control)}
			{@const press = said(control, words)}
			{@const does = held(control, words)}
			<li>
				{#each keysNamed(PRESSES[control]) as keys, at (keys)}
					{#if at > 0}<span class="or">{t('engine.controls.or')}</span>{/if}<kbd>{keys}</kbd>
				{/each}
				{does ? t('engine.controls.held', { press, does }) : press}
			</li>
		{/each}
	{/if}
	{#if !touch}
		<li><kbd>{t('engine.controls.leave.keys')}</kbd> {t('engine.controls.leave')}</li>
	{/if}
</ul>

<style>
	.controls {
		position: absolute;
		left: 50%;
		top: var(--sp-4);
		transform: translateX(-50%);
		display: flex;
		flex-wrap: wrap;
		justify-content: center;
		gap: var(--sp-1) var(--sp-4);
		max-width: calc(100% - 2 * var(--sp-4));
		margin: 0;
		padding: var(--sp-2) var(--sp-4);
		list-style: none;
		border-radius: var(--radius-soft);
		background: var(--on-world-card);
		color: var(--on-world-quiet);
		pointer-events: none;
	}
	.or {
		margin-right: var(--sp-1);
	}
	kbd {
		margin-right: var(--sp-1);
		padding: 0 var(--sp-1);
		border: 1.5px solid var(--on-world-edge);
		border-radius: calc(var(--radius-soft) / 2);
		color: var(--on-world);
		font: inherit;
		font-weight: var(--fw-bold);
	}
</style>

<script lang="ts">
	import type { WebPlugin } from '$lib/plugins/plugin';
	import type { Acting } from './acts.svelte';
	import Controls from './Controls.svelte';
	import Pad from './Pad.svelte';
	import PromptLine from './Prompt.svelte';
	import { padded } from './reads';
	import StickDrawn from './Stick.svelte';

	// What a person can act on, over the engine: the prompt, and while the
	// controls are lent the keys' row, or on a touch screen the pad, which
	// brings the way to leave.
	interface Props {
		acting: Acting;
		/** The plugins on: an offer and the controls are read in their own plugin's words. */
		plugins: readonly WebPlugin[];
		touch: boolean;
		/** Presses a key or lets it go, by the name the web gives it. */
		onkey: (code: string, down: boolean) => void;
	}

	let { acting, plugins, touch, onkey }: Props = $props();

	/** The holder's words, for its controls. */
	const words = $derived(plugins.find((plugin) => plugin.name === acting.holder)?.words);
	/** A touch screen's pad stands in for the thumbs while the controls are lent. */
	const pad = $derived(touch && acting.lent);
</script>

{#if acting.stopped}
	<Controls stopped {touch} />
{:else if acting.holder && !touch}
	<Controls controls={acting.holding} {words} />
{/if}
{#if !pad}
	<PromptLine
		prompt={acting.prompt}
		at={acting.at}
		ring={acting.ring}
		taps={acting.taps}
		pulse={acting.holds}
		{plugins}
		{touch}
		onkey={(down) => onkey('KeyE', down)}
	/>
{/if}
{#if touch && acting.stick}
	<StickDrawn stick={acting.stick} />
{/if}
{#if pad}
	<Pad
		controls={padded(acting.holding)}
		sticking={acting.stick !== null}
		reading={acting.readsPointer}
		{words}
		{onkey}
		onclear={(part) => (acting.clear = part)}
	/>
{/if}

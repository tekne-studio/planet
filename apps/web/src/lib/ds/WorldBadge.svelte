<script lang="ts">
	import type { HTMLButtonAttributes } from 'svelte/elements';
	import Icon, { type IconName } from './Icon.svelte';

	// A thing in the world offered without words over it: a small dark
	// circle with an icon, of the cards' family, for what is itself looked
	// at, a picture, so the offer never covers it. The words are its label.
	// The button is a finger wide on a touch screen, the circle drawn
	// smaller in its middle. The whole badge is the button.
	interface Props extends HTMLButtonAttributes {
		icon: IconName;
		/** The thing and what a tap does, read by assistive tech. */
		label: string;
	}

	let { icon, label, ...rest }: Props = $props();
</script>

<button type="button" class="badge" aria-label={label} {...rest}>
	<span class="disc"><Icon name={icon} /></span>
</button>

<style>
	.badge {
		--disc: calc(2 * var(--world-badge-icon));
		display: inline-grid;
		place-items: center;
		width: max(var(--disc), var(--key-mark));
		height: max(var(--disc), var(--key-mark));
		padding: 0;
		border: none;
		border-radius: var(--radius-round);
		background: none;
		color: var(--on-world);
		cursor: pointer;
		user-select: none;
		-webkit-user-select: none;
		-webkit-touch-callout: none;
		touch-action: none;
	}
	.badge:focus-visible {
		outline: var(--bw) solid var(--on-world);
		outline-offset: var(--sp-1);
	}
	.disc {
		display: grid;
		place-items: center;
		--icon-side: var(--world-badge-icon);
		width: var(--disc);
		height: var(--disc);
		border-radius: var(--radius-round);
		background: var(--on-world-card);
		box-shadow: inset 0 0 0 var(--bw) var(--on-world-edge);
	}
</style>

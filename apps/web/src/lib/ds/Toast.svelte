<script lang="ts">
	import type { Snippet } from 'svelte';
	import Spinner from './Spinner.svelte';

	// A small notice over the world, of something that goes on by itself: it
	// takes no keys and covers no control. Whoever shows it takes it away.
	interface Props {
		/** Whether what it says is still going on. */
		busy?: boolean;
		children: Snippet;
		/** A button or two, for one that waits on the person. */
		actions?: Snippet;
	}

	let { busy = false, children, actions }: Props = $props();
</script>

<div class="toast">
	{#if busy}<Spinner />{/if}
	<span role="status">{@render children()}</span>
	{#if actions}{@render actions()}{/if}
</div>

<style>
	.toast {
		display: flex;
		align-items: center;
		gap: var(--sp-3);
		box-sizing: border-box;
		max-width: 100%;
		min-height: var(--control-h);
		padding: var(--sp-2) var(--sp-3);
		border: var(--bw) solid var(--border-strong);
		background: var(--bg-overlay);
		color: var(--text);
		backdrop-filter: blur(var(--sp-2));
		font-variant-numeric: tabular-nums;
	}
	span {
		min-width: 0;
	}
	.toast > :global(:not(span)) {
		flex: none;
	}
</style>

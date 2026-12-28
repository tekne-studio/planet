<script lang="ts">
	import type { Snippet } from 'svelte';

	// One row that says where one is and holds what is done there, over the
	// engine canvas: a name, what is read beside it, a button or two. What is
	// read at a glance and seldom needed goes on a quiet second line. The
	// first thing in the row marked `data-name` gives way when room is short.
	interface Props {
		/** Accessible name of the row. */
		label: string;
		/** The second line. */
		quiet?: Snippet;
		children: Snippet;
	}

	let { label, quiet, children }: Props = $props();
</script>

<div class="bar" role="group" aria-label={label}>
	<div class="row">{@render children()}</div>
	{#if quiet}<div class="quiet">{@render quiet()}</div>{/if}
</div>

<style>
	.bar {
		--control-bg: transparent;
		box-sizing: border-box;
		max-width: 100%;
		border: var(--bw) solid var(--border-strong);
		background: var(--bg-overlay);
		color: var(--text);
		backdrop-filter: blur(var(--sp-2));
		font-variant-numeric: tabular-nums;
		white-space: nowrap;
	}
	.row {
		display: flex;
		align-items: center;
		gap: var(--sp-3);
		min-height: calc(var(--control-h) - 2 * var(--bw));
		padding: 0 var(--sp-3);
	}
	/* The row is the border of what is in it. */
	.row :global(.icon-button) {
		flex: none;
		border-color: transparent;
		background-clip: padding-box;
	}
	/* A button at an end of the row fills it to the edge. */
	.row > :global(.icon-button:first-child) {
		margin: calc(-1 * var(--bw)) 0 calc(-1 * var(--bw)) calc(-1 * (var(--sp-3) + var(--bw)));
	}
	.row > :global(:last-child:is(.icon-button, .menu)) {
		margin: calc(-1 * var(--bw)) calc(-1 * (var(--sp-3) + var(--bw))) calc(-1 * var(--bw)) 0;
	}
	.row > :global([data-name]) {
		flex: 1 1 auto;
		min-width: 0;
		overflow: hidden;
		font-weight: var(--fw-bold);
		letter-spacing: var(--ls-caps);
		text-align: start;
		text-overflow: ellipsis;
		text-transform: uppercase;
	}
	.quiet {
		display: flex;
		justify-content: center;
		gap: var(--sp-3);
		padding: 0 var(--sp-3) var(--sp-1);
		color: var(--text-muted);
	}
</style>

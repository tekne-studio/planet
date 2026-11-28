<script lang="ts">
	// A picture viewed whole: its name, quiet, just under it, or over its
	// lower edge where the view ends first. The engine says where the
	// picture lies on the view, again as the view changes shape; this only
	// draws there.
	interface Props {
		name: string;
		/** Where the picture lies, fractions of the view from its top left: `[left, top, right, bottom]`. */
		at: [number, number, number, number];
	}

	let { name, at }: Props = $props();
	const [left, , right, bottom] = $derived(at);
	let height = $state(0);
</script>

<div class="caption" aria-live="polite">
	<p
		bind:offsetHeight={height}
		style:left="{((left + right) / 2) * 100}%"
		style:top="min({bottom * 100}% + var(--sp-2), 100% - var(--sp-2) - {height}px)"
	>
		{name}
	</p>
</div>

<style>
	.caption {
		position: absolute;
		inset: 0;
		overflow: hidden;
		pointer-events: none;
	}
	p {
		position: absolute;
		max-width: 60%;
		margin: 0;
		padding: var(--sp-1) var(--sp-3);
		transform: translateX(-50%);
		overflow: hidden;
		border-radius: var(--radius-soft);
		background: var(--on-world-card);
		color: var(--on-world-quiet);
		text-overflow: ellipsis;
		white-space: nowrap;
	}
</style>

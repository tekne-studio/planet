<script lang="ts">
	import Range from './Range.svelte';

	// One number in a range, with its label and its value in sight. `oninput`
	// fires while dragging: what it tunes should answer at once.
	interface Props {
		label: string;
		value: number;
		min: number;
		max: number;
		step?: number;
		disabled?: boolean;
		/** How the value is shown. Default: two decimals. */
		format?: (value: number) => string;
		/** While dragging: what it tunes should answer at once. */
		oninput?: (value: number) => void;
		/** Once, when the drag ends: for what should not run per frame. */
		onchange?: (value: number) => void;
	}

	let {
		label,
		value,
		min,
		max,
		step = 0.01,
		disabled = false,
		format = (n) => n.toFixed(2),
		oninput,
		onchange
	}: Props = $props();
</script>

<label class="slider" class:slider--off={disabled}>
	<span class="head">
		<span>{label}</span>
		<output>{format(value)}</output>
	</span>
	<Range {label} {value} {min} {max} {step} {disabled} {oninput} {onchange} />
</label>

<style>
	.slider {
		display: flex;
		flex-direction: column;
		gap: var(--sp-1);
	}
	.slider--off {
		color: var(--text-muted);
	}
	.head {
		display: flex;
		justify-content: space-between;
		gap: var(--sp-3);
	}
	output {
		color: var(--text-muted);
		font-variant-numeric: tabular-nums;
	}
</style>

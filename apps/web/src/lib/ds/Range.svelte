<script lang="ts">
	// The bar and its thumb: what Slider and Stepper drag. A page uses those,
	// which say what the number is.
	interface Props {
		label: string;
		value: number;
		min: number;
		max: number;
		step: number;
		disabled?: boolean;
		oninput?: (value: number) => void;
		onchange?: (value: number) => void;
	}

	let { label, value, min, max, step, disabled = false, oninput, onchange }: Props = $props();
</script>

<input
	type="range"
	aria-label={label}
	{min}
	{max}
	{step}
	{value}
	{disabled}
	oninput={(event) => oninput?.(event.currentTarget.valueAsNumber)}
	onchange={(event) => onchange?.(event.currentTarget.valueAsNumber)}
/>

<style>
	input {
		appearance: none;
		width: 100%;
		height: var(--sp-4);
		margin: 0;
		background: transparent;
		cursor: pointer;
	}
	input:disabled {
		cursor: not-allowed;
	}
	input::-webkit-slider-runnable-track {
		height: var(--bw);
		background: var(--border-strong);
	}
	input::-moz-range-track {
		height: var(--bw);
		background: var(--border-strong);
	}
	input::-webkit-slider-thumb {
		appearance: none;
		width: var(--sp-3);
		height: var(--sp-4);
		margin-top: calc((var(--bw) - var(--sp-4)) / 2);
		border: none;
		border-radius: var(--radius);
		background: var(--action);
	}
	input::-moz-range-thumb {
		width: var(--sp-3);
		height: var(--sp-4);
		border: none;
		border-radius: var(--radius);
		background: var(--action);
	}
	input:disabled::-webkit-slider-thumb {
		background: var(--text-muted);
	}
	input:disabled::-moz-range-thumb {
		background: var(--text-muted);
	}
	input:focus-visible {
		outline: var(--bw) solid var(--focus);
		outline-offset: var(--sp-1);
	}
</style>

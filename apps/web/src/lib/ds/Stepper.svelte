<script lang="ts">
	// A whole number one step at a time: less, the number, more. The number is
	// typed over for a long way, and the arrow keys step it from there. For a
	// count of things, where a slider would be too fine; with `bar`, one stands
	// under it to drag, for a range best found by eye.
	import IconButton from './IconButton.svelte';
	import Range from './Range.svelte';

	interface Props {
		/** What the number is of, shown before it. */
		label: string;
		value: number;
		min?: number;
		max?: number;
		/** The names of the two buttons. */
		lessLabel: string;
		moreLabel: string;
		/** A bar to drag, from `min` to `max`. */
		bar?: boolean;
		disabled?: boolean;
		onchange: (value: number) => void;
	}

	let { label, value, min = -Infinity, max = Infinity, lessLabel, moreLabel, bar = false, disabled = false, onchange }: Props = $props();

	function set(to: number) {
		const next = Math.min(max, Math.max(min, Math.round(to)));
		if (next !== value) onchange(next);
	}

	/** What was typed is the number, or the field says again what it is. */
	function typed(field: HTMLInputElement) {
		const text = field.value.trim();
		if (text && Number.isFinite(Number(text))) set(Number(text));
		field.value = String(value);
	}

	function key(event: KeyboardEvent & { currentTarget: HTMLInputElement }) {
		const by = { ArrowUp: 1, ArrowDown: -1 }[event.key];
		if (by) {
			event.preventDefault();
			set(value + by);
		} else if (event.key === 'Enter') {
			event.preventDefault();
			typed(event.currentTarget);
		}
	}
</script>

<div class="stepper" role="group" aria-label={label}>
	<span class="label">{label}</span>
	<IconButton icon="minus" label={lessLabel} disabled={disabled || value <= min} onclick={() => set(value - 1)} />
	<input type="text" inputmode="numeric" aria-label={label} {value} {disabled} onchange={(event) => typed(event.currentTarget)} onkeydown={key} />
	<IconButton icon="plus" label={moreLabel} disabled={disabled || value >= max} onclick={() => set(value + 1)} />
	{#if bar}<div class="bar"><Range {label} {value} {min} {max} step={1} disabled={disabled || min >= max} oninput={set} /></div>{/if}
</div>

<style>
	.stepper {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--sp-2);
	}
	.bar {
		flex-basis: 100%;
	}
	.label {
		flex: 1;
		color: var(--text-muted);
	}
	input {
		width: 7ch;
		min-height: var(--control-h);
		padding: 0 var(--sp-1);
		border: var(--bw) solid var(--border-strong);
		border-radius: var(--radius);
		background: var(--bg);
		color: var(--text);
		font: inherit;
		text-align: center;
	}
	input:disabled {
		opacity: 0.4;
		cursor: not-allowed;
	}
</style>

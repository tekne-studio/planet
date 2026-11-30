<script lang="ts">
	import type { Snippet } from 'svelte';

	// A yes or no with its label. The mark is a filled square, the design
	// system's one shape; an icon marks an action, never a state.
	interface Props {
		/** What the box shows: a click asks `onchange`, and the box turns when this does. */
		checked: boolean;
		disabled?: boolean;
		onchange?: (checked: boolean) => void;
		/** The label: clickable. */
		children: Snippet;
	}

	let { checked, disabled = false, onchange, children }: Props = $props();

	// The click turned the input; it shows `checked` again, which a parent
	// that took the click has already turned, and one that asks someone
	// else turns once they answer.
	function asked(input: HTMLInputElement) {
		onchange?.(input.checked);
		input.checked = checked;
	}
</script>

<label class="check" class:check--off={disabled}>
	<input type="checkbox" {checked} {disabled} onchange={(e) => asked(e.currentTarget)} />
	<span class="box" aria-hidden="true"></span>
	<span>{@render children()}</span>
</label>

<style>
	.check {
		display: flex;
		align-items: center;
		gap: var(--sp-3);
		min-height: var(--control-h);
		cursor: pointer;
	}
	.check--off {
		color: var(--text-muted);
		cursor: not-allowed;
	}
	input {
		position: absolute;
		opacity: 0;
		pointer-events: none;
	}
	.box {
		flex-shrink: 0;
		width: var(--sp-4);
		height: var(--sp-4);
		border: var(--bw) solid var(--border-strong);
		background: transparent;
		box-shadow: inset 0 0 0 var(--sp-1) var(--bg);
	}
	.check:has(input:checked) .box {
		background: var(--action);
	}
	.check:has(input:focus-visible) .box {
		outline: var(--bw) solid var(--focus);
		outline-offset: var(--sp-1);
	}
</style>

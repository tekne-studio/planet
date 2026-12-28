<script lang="ts">
	import IconButton from './IconButton.svelte';

	// What is done seldom, behind one button: a short list under it, each
	// line a thing to do or a place to go. It closes on a choice, on Escape
	// and on a press or a focus elsewhere.
	interface Item {
		label: string;
		/** Where it goes; without it, `onselect` is called. */
		href?: string;
		disabled?: boolean;
		onselect?: () => void;
	}
	interface Props {
		label: string;
		items: readonly Item[];
	}

	let { label, items }: Props = $props();

	let open = $state(false);
	let menu: HTMLDivElement;

	function onkeydown(event: KeyboardEvent) {
		if (event.key !== 'Escape' || !open) return;
		event.preventDefault();
		event.stopPropagation();
		open = false;
	}

	function choose(item: Item) {
		open = false;
		item.onselect?.();
	}
</script>

<svelte:window onpointerdown={(event) => open && !menu.contains(event.target as Node) && (open = false)} />

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div class="menu" bind:this={menu} {onkeydown} onfocusout={(event) => event.relatedTarget && !menu.contains(event.relatedTarget as Node) && (open = false)}>
	<IconButton icon="ellipsis" {label} aria-expanded={open} onclick={() => (open = !open)} />
	{#if open}
		<ul>
			{#each items as item (item.label)}
				<li>
					{#if item.href}
						<a href={item.href}>{item.label}</a>
					{:else}
						<button type="button" disabled={item.disabled} onclick={() => choose(item)}>{item.label}</button>
					{/if}
				</li>
			{/each}
		</ul>
	{/if}
</div>

<style>
	.menu {
		position: relative;
		display: inline-grid;
	}
	ul {
		position: absolute;
		top: calc(100% + var(--sp-2));
		right: 0;
		z-index: var(--z-topbar);
		min-width: max-content;
		margin: 0;
		padding: var(--sp-2) 0;
		border: var(--bw) solid var(--border-strong);
		background: var(--bg);
		list-style: none;
	}
	a,
	button {
		box-sizing: border-box;
		display: flex;
		align-items: center;
		width: 100%;
		min-height: var(--control-h);
		padding: 0 var(--sp-4);
		border: none;
		background: none;
		color: var(--text);
		font: inherit;
		text-align: left;
		text-decoration: none;
		cursor: pointer;
	}
	:is(a, button:not(:disabled)):is(:hover, :focus-visible) {
		outline: none;
		background: var(--action);
		color: var(--action-text);
	}
	button:disabled {
		opacity: 0.4;
		cursor: not-allowed;
	}
</style>

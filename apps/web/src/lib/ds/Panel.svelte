<script lang="ts">
	import type { Snippet } from 'svelte';
	import { sideHere } from './Side.svelte';

	// A bordered box that floats over the engine canvas. It stands at a side,
	// under the button of the row that opened it (`Side`) and short of the row
	// at the foot; on a narrow screen along the foot, over half of what is seen at most.
	// Or in the top left corner, or in the middle, as wide as its content up
	// to a page. A large panel is of a fixed size, a page wide
	// and most of the height, whatever it shows: one with sections keeps still
	// as they change. On a phone it is the whole screen.
	// Its title row stays while what is under it scrolls, once it does not
	// fit; the bar's room at the edge is kept, so nothing moves when it
	// comes. A large panel's content brings its own scroller, which runs to
	// the panel's right and bottom edges, so the bar hugs the edge, and pads
	// its content by `--panel-pad`.
	interface Props {
		title: string;
		/** Sits opposite the title, for example a way out. */
		aside?: Snippet;
		corner?: 'top-left' | 'side' | 'middle';
		/** At a fixed size, the whole screen on a phone. */
		large?: boolean;
		children: Snippet;
	}

	let { title, aside, corner = 'top-left', large = false, children }: Props = $props();

	const { at: side, laid } = sideHere();
</script>

<section class="panel panel--{corner}" class:panel--left={corner === 'side' && side === 'left'} class:panel--large={large} {@attach corner === 'side' && laid}>
	<header>
		<h2>{title}</h2>
		{#if aside}{@render aside()}{/if}
	</header>
	<div class="content">
		{@render children()}
	</div>
</section>

<style>
	.panel {
		position: absolute;
		z-index: var(--z-panel);
		display: flex;
		flex-direction: column;
		gap: var(--sp-4);
		width: min(var(--panel-w), calc(100% - 2 * var(--sp-4)));
		max-height: calc(100% - 2 * var(--sp-4));
		overflow: hidden;
		padding: var(--sp-4) var(--sp-4) 0;
		border: var(--bw) solid var(--border-strong);
		background: var(--bg-overlay);
		color: var(--text);
		backdrop-filter: blur(var(--sp-2));
	}
	.content {
		display: flex;
		flex-direction: column;
		gap: var(--sp-4);
		flex: 1;
		min-height: 0;
		margin-right: calc(-1 * var(--sp-4));
		padding: 0 calc(var(--sp-4) - var(--scroll-w)) var(--sp-4) 0;
		overflow-y: auto;
		scrollbar-gutter: stable;
	}
	.panel--top-left {
		top: var(--sp-4);
		left: var(--sp-4);
	}
	/* It stops short of the button at the foot of its corner. */
	.panel--top-left {
		max-height: calc(100% - 2 * var(--sp-4) - var(--sp-5) - var(--control-h) - 2 * var(--bw));
	}
	.panel--side {
		top: calc(2 * var(--sp-4) + var(--control-h) + 2 * var(--bw));
		right: var(--sp-4);
		max-height: calc(100% - 3 * var(--sp-4) - var(--sp-5) - 2 * var(--control-h) - 4 * var(--bw));
	}
	.panel--side.panel--left {
		right: auto;
		left: var(--sp-4);
	}
	@media (max-width: 640px) {
		.panel--side,
		.panel--side.panel--left {
			top: auto;
			right: var(--sp-4);
			bottom: var(--sp-4);
			left: var(--sp-4);
			width: auto;
			max-height: 56%;
		}
	}
	/* In the middle, short of the rows of buttons above and below it. */
	.panel--middle {
		top: 50%;
		left: 50%;
		translate: -50% -50%;
		width: max-content;
		max-width: min(var(--page-wide), calc(100% - 2 * var(--sp-4)));
		max-height: calc(100% - 2 * (var(--sp-5) + var(--sp-4) + var(--control-h) + 2 * var(--bw)));
	}
	.panel--large {
		--panel-pad: var(--sp-6);
		width: min(var(--page-wide), calc(100% - 2 * var(--sp-4)));
		height: var(--panel-large-h);
		padding: var(--sp-5) 0 0 var(--panel-pad);
	}
	.panel--large > .content {
		margin: 0;
		padding: 0;
		overflow: visible;
	}
	@media (max-width: 640px) {
		.panel--large.panel--large {
			inset: 0;
			translate: none;
			width: 100%;
			max-width: none;
			height: 100%;
			max-height: none;
			--panel-pad: var(--sp-4);
			z-index: var(--z-topbar);
			padding: var(--sp-4) 0 0 var(--panel-pad);
			border: none;
			background: var(--bg);
		}
	}
	.panel--large > header {
		padding-right: var(--panel-pad);
	}
	header {
		display: flex;
		justify-content: space-between;
		gap: var(--sp-3);
	}
	h2 {
		letter-spacing: var(--ls-caps);
		text-transform: uppercase;
	}
</style>

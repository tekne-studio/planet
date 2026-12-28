<script lang="ts">
	import type { Snippet } from 'svelte';
	import { IconButton } from '$lib/ds';
	import { t } from '$lib/i18n';
	import type { WebPlugin } from '$lib/plugins/plugin';
	import type { Frame } from './frame.svelte';

	// The row across the top, the same over a world and over a build alone:
	// on the left the tools, the plugins' and then the page's own, each
	// opening its panel, dimmed while the link to the world is down unless its
	// panel is open, to be closed; in the middle the page's bar, which says
	// where one is, and under it what the page has to say for a moment; on the
	// right the page's own buttons. On a narrow screen the bar is a row of its
	// own under the two corners. Out of sight while a game has a touch screen,
	// and kept, for what the bar holds.
	interface Props {
		frame: Frame;
		/** The plugins whose layers stand. */
		plugins: readonly WebPlugin[];
		hidden?: boolean;
		/** Whether the bar gives its place to the keys of a game being played. It is kept, for what it holds, and what is said for a moment, a `.notice`, is said under them. */
		played?: boolean;
		bar?: Snippet;
		/** The page's own tools, after the plugins'. */
		tools?: Snippet;
		corner: Snippet;
		/** Where the row ends, down the page. */
		foot?: number;
	}

	let { frame, plugins, hidden = false, played = false, bar, tools, corner, foot = $bindable(0) }: Props = $props();

	let row = $state<HTMLElement>();
	let tall = $state(0);
	$effect(() => {
		foot = row ? row.offsetTop + tall : 0;
	});
</script>

<div class="top" {hidden} bind:this={row} bind:offsetHeight={tall}>
	<nav class="tools" aria-label={t('engine.tools')}>
		{#each plugins as plugin (plugin.name)}
			{#each plugin.tools ?? [] as tool (tool.icon)}
				{#if tool.offered(frame.layerOf(plugin.name))}
					<IconButton
						icon={tool.icon}
						label={tool.key ? `${tool.label()} · ${tool.key}` : tool.label()}
						aria-expanded={frame.pressed(plugin.name, tool)}
						disabled={frame.layerOf(plugin.name).dropped && !frame.pressed(plugin.name, tool)}
						onclick={() => frame.press(plugin.name, tool)}
					/>
				{/if}
			{/each}
		{/each}
		{@render tools?.()}
	</nav>
	<div class="middle" class:played>{@render bar?.()}</div>
	<nav class="corner" aria-label={t('engine.bar')}>{@render corner()}</nav>
</div>

<style>
	.top {
		--control-bg: var(--bg-overlay);
		position: absolute;
		inset: var(--sp-4) var(--sp-4) auto;
		z-index: var(--z-panel);
		display: grid;
		grid-template-columns: 1fr minmax(0, auto) 1fr;
		align-items: start;
		gap: var(--sp-3);
		pointer-events: none;
	}
	.top[hidden] {
		display: none;
	}
	.top > :global(* > *) {
		pointer-events: auto;
	}
	.tools,
	.corner {
		display: flex;
		gap: var(--sp-2);
	}
	.corner {
		justify-content: flex-end;
	}
	.middle {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: var(--sp-2);
		min-width: 0;
	}
	.played > :global(:not(.notice)) {
		visibility: hidden;
	}
	@media (max-width: 640px) {
		.top {
			grid-template-columns: 1fr auto;
		}
		.middle {
			grid-area: 2 / 1 / auto / -1;
			align-items: stretch;
		}
	}
</style>

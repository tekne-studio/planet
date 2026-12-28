<script lang="ts" module>
	import { getContext } from 'svelte';
	import type { Attachment } from 'svelte/attachments';

	/** A side of the row of buttons across the top. */
	export type At = 'left' | 'right';

	/** What a `Side` tells what is mounted in it. */
	interface Here {
		at: At;
		/** On what is opened there: says where it lies. */
		laid: Attachment<HTMLElement>;
	}

	const KEY = Symbol('side');
	const NOWHERE: Here = { at: 'right', laid: () => {} };

	/** The side what is mounted here opens on, the right unless a `Side` round it says the left, and what says where it lies. */
	export const sideHere = (): Here => getContext<Here | undefined>(KEY) ?? NOWHERE;
</script>

<script lang="ts">
	import { setContext, type Snippet } from 'svelte';

	// What is opened from one side of the row across the top: every panel in
	// it opens under that side, so none says where by itself. It draws
	// nothing of its own, and says what the panel open in it covers, so what
	// is seen can keep clear of it.
	interface Props {
		at: At;
		/** Hears where the panel open in it lies on the page, as it lays out, and null as it goes. */
		oncover?: (box: DOMRectReadOnly | null) => void;
		children: Snippet;
	}

	let { at, oncover, children }: Props = $props();

	const laid: Attachment<HTMLElement> = (panel) => {
		const seen = new ResizeObserver(() => oncover?.(panel.getBoundingClientRect()));
		seen.observe(panel);
		// It moves with the page it is laid against, its own size the same.
		seen.observe(document.documentElement);
		return () => {
			seen.disconnect();
			oncover?.(null);
		};
	};

	// svelte-ignore state_referenced_locally
	setContext(KEY, { at, laid });
</script>

{@render children()}

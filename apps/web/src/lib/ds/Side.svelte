<script lang="ts" module>
	import { getContext } from 'svelte';

	/** A side of the row of buttons across the top. */
	export type At = 'left' | 'right';

	const KEY = Symbol('side');

	/** The side what is mounted here opens on: the right, unless a `Side` round it says the left. */
	export const sideHere = (): At => getContext<At | undefined>(KEY) ?? 'right';
</script>

<script lang="ts">
	import { setContext, type Snippet } from 'svelte';

	// What is opened from one side of the row across the top: every panel in
	// it opens under that side, so none says where by itself. It draws
	// nothing of its own.
	interface Props {
		at: At;
		children: Snippet;
	}

	let { at, children }: Props = $props();

	// svelte-ignore state_referenced_locally
	setContext(KEY, at);
</script>

{@render children()}

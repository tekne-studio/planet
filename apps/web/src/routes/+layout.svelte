<script lang="ts">
	import '$lib/ds/base.css';
	import { keepScale } from '$lib/scale';
	import { onMount } from 'svelte';
	import type { LayoutProps } from './$types';

	let { children }: LayoutProps = $props();

	onMount(() => keepScale(document));
</script>

{@render children()}

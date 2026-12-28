<script lang="ts">
	import { onMount } from 'svelte';
	import { Dialog } from '$lib/ds';
	import { t } from '$lib/i18n';

	// Said over the page once the engine has ended, whatever ended it: a
	// panic or its GPU lost. The one way on is the page loaded anew. A page
	// mounts it while `ended` says so, with what a reload means there.
	interface Props {
		/** What the person finds after the reload, or loses by it. */
		body: string;
	}

	let { body }: Props = $props();

	// The pointer the world held is the person's again, to answer with.
	onMount(() => {
		if (document.pointerLockElement) document.exitPointerLock();
	});

	/** Never done: the button waits until the page goes. */
	function reload(): Promise<void> {
		location.reload();
		return new Promise(() => {});
	}
</script>

<Dialog open unasked title={t('engine.gone.title')} confirmLabel={t('engine.gone.reload')} onconfirm={reload}>
	<p>{body}</p>
</Dialog>

<script lang="ts">
	import { onMount } from 'svelte';
	import { Checkbox } from '$lib/ds';
	import type { LayerProps } from '$lib/plugins/plugin';
	import { t } from './words';

	// Items' one setting, the world's: whether two players at a cabinet share
	// one game. The box shows what the world says, never the click: asked
	// as the panel opens, it waits from a click until the world says the
	// setting again, to everyone when it changes and to the asker when it
	// did not, or until the click is refused.
	let { seam, online }: LayerProps = $props();

	/** What the world said to this session; null until it says. */
	let together = $state<boolean | null>(null);
	let asked = $state(false);

	onMount(() => {
		const stop = seam.listen((kind, event) => {
			if (kind === 'settings') {
				together = typeof event.together === 'boolean' ? event.together : null;
				asked = false;
			} else if (kind === 'refused') {
				asked = false;
			}
		});
		seam.command('state');
		return stop;
	});

	function choose(on: boolean) {
		asked = true;
		seam.command('together', { on });
	}
</script>

<Checkbox checked={together ?? false} disabled={!online || together === null || asked} onchange={choose}>
	{t('settings.together')}
</Checkbox>
<p class="note">{t('settings.together.note')}</p>

<style>
	.note {
		color: var(--text-muted);
	}
</style>

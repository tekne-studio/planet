<script lang="ts">
	import { Button, Fold, Stepper } from '$lib/ds';
	import { n } from '$lib/i18n';
	import type { Cuts } from './protocol';
	import { t } from './words';

	// A cut across what is seen alone, from under: how high it is, and what
	// would leave, which the world shows marked. Open, it is set at nothing.
	interface Props {
		/** The cut set, as the engine says it; null while none is. */
		cuts: Cuts | null;
		/** The folds it opens and closes with. */
		group: string;
		/** Sets it this many blocks over the floor, or none. */
		oncut: (height: number | null) => void;
		/** Takes away what stands under it. */
		oncutoff: () => void;
	}

	let { cuts, group, oncut, oncutoff }: Props = $props();

	let open = $state(false);
	let asked = false;
	/** Whether the engine has said the cut of this opening. */
	let set = false;

	$effect(() => {
		if (open === asked) return;
		[asked, set] = [open, false];
		oncut(open ? 0 : null);
	});

	// What took the hand meanwhile, a copy or a build brought, ended the cut.
	$effect(() => {
		if (cuts) set = true;
		else if (set) open = false;
	});

	/** Cuts, and sets the next one at nothing. */
	function cutOff() {
		set = false;
		oncutoff();
		oncut(0);
	}

	const counted = (count: number, one: 'cut.block' | 'cut.item', many: 'cut.blocks' | 'cut.items') => t(count === 1 ? one : many, { n: n(count) });
	/** What would leave, naming only what is there. */
	const leaving = $derived(
		cuts ? [...(cuts.cells ? [counted(cuts.cells, 'cut.block', 'cut.blocks')] : []), ...(cuts.parts ? [counted(cuts.parts, 'cut.item', 'cut.items')] : [])] : []
	);
</script>

<Fold title={t('cut')} {group} bind:open>
	<Stepper
		label={t('cut.height')}
		value={cuts?.height ?? 0}
		min={0}
		max={cuts?.most ?? 0}
		bar
		lessLabel={t('bring.lower')}
		moreLabel={t('bring.raise')}
		onchange={oncut}
	/>
	<p role="status">{leaving.length ? t('cut.leaving', { what: leaving.join(t('cut.and')) }) : t('cut.nothing')}</p>
	<div class="pair">
		<Button type="button" disabled={!leaving.length} onclick={cutOff}>{t('cut.off')}</Button>
		<Button variant="ghost" type="button" onclick={() => (open = false)}>{t('bring.drop')}</Button>
	</div>
</Fold>

<style>
	.pair {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: var(--sp-2);
	}
</style>

<script lang="ts">
	import { Button, Checkbox, Fold, Segmented } from '$lib/ds';
	import { n } from '$lib/i18n';
	import { reaches, type Within } from './protocol';
	import { t } from './words';

	// What stands around the body, deleted: how far, shown in the world, what
	// of it is there, and which of the two goes, the blocks and the items.
	interface Props {
		/** How far around the body, in cells, null while none is shown. */
		reach: number | null;
		/** What stands in it, null while no reach is shown. */
		within: Within | null;
		/** Whether something else holds the hand. */
		waits: boolean;
		/** Whether what was asked for is on its way out of the world. */
		going: boolean;
		/** The folds it opens and closes with. */
		group: string;
		onreach: (reach: number) => void;
		onraze: (what: { cells: boolean; parts: boolean }) => void;
	}

	let { reach, within, waits, going, group, onreach, onraze }: Props = $props();

	let [cells, parts] = $state([true, true]);

	const options = reaches.map((cells) => ({ value: String(cells), label: `${cells / 2} m` }));

	const counted = (count: number, one: Parameters<typeof t>[0], many: Parameters<typeof t>[0]) => (count ? [t(count === 1 ? one : many, { n: n(count) })] : []);
	const items = $derived(
		within
			? [
					...counted(within.parts, 'cut.item', 'cut.items'),
					...counted(within.landmarks, 'raze.landmark', 'raze.landmarks'),
					...counted(within.portals, 'raze.portal', 'raze.portals')
				]
			: []
	);
	const blocks = $derived(within?.cells ? counted(within.cells, 'cut.block', 'cut.blocks') : []);
	const empty = $derived(counted(within?.empty ?? 0, 'raze.empty', 'raze.empties'));

	const cellsLabel = $derived(within === null ? t('raze.cells') : within.cells === null ? t('raze.counting') : (blocks[0] ?? t('raze.cells.none')));
	const partsLabel = $derived(within === null ? t('raze.parts') : items.length ? items.join(t('raze.and')) : t('raze.parts.none'));

	/** Whether what is picked is there, and all of it is known. */
	const some = $derived(within !== null && within.cells !== null && ((cells && blocks.length + empty.length > 0) || (parts && items.length > 0)));
</script>

<Fold title={t('raze')} {group}>
	<span class="muted">{t('raze.around')}</span>
	<Segmented {options} value={String(reach ?? '')} label={t('raze.around')} onselect={(value) => onreach(Number(value))} />
	<Checkbox checked={cells} onchange={(on) => (cells = on)}>{cellsLabel}</Checkbox>
	<Checkbox checked={parts} onchange={(on) => (parts = on)}>{partsLabel}</Checkbox>
	{#if cells && empty.length}<p class="muted">{empty[0]}</p>{/if}
	<Button variant="danger" type="button" disabled={!some || waits} loading={going} onclick={() => onraze({ cells, parts })}>{t('raze.go')}</Button>
	<p class="muted">{t('raze.undo')}</p>
</Fold>

<style>
	.muted {
		color: var(--text-muted);
	}
</style>

<script lang="ts">
	import { Alert, Button, Checkbox, Segmented, VectorInput } from '$lib/ds';
	import { n } from '$lib/i18n';
	import { footings, type Brought, type Footing } from './protocol';
	import { t } from './words';

	// A build in hand: it is seen where it would stand, and this turns it,
	// moves it, picks how it meets the ground where there is a choice, and
	// places it or lets it go.
	interface Props {
		brought: Brought;
		/** Whether it is on its way to the world. */
		standing: boolean;
		onturn: (quarters: number) => void;
		/** Move it so many cells more. */
		onshift: (by: [number, number, number]) => void;
		onmeet: (footing: Footing) => void;
		onhold: (on: boolean) => void;
		onstand: () => void;
		ondrop: () => void;
	}

	let { brought, standing, onturn, onshift, onmeet, onhold, onstand, ondrop }: Props = $props();

	/** The ways there are for this build: the others take what its file says of the ground. */
	const footingOptions = $derived(
		footings
			.filter((value) => value === 'as_is' || (value === 'pillars' ? brought.pillars : brought.stood))
			.map((value) => ({ value, label: t(`bring.${value}`) }))
	);

	/** How far it is moved at most, in blocks. */
	const FAR = 1024;

	/** Moves it to so many blocks from the body: along the two ways, and up. */
	function moved([toU, toV, toUp]: number[]) {
		const [u, v, up] = brought.by;
		onshift([Math.round(toU) - u, Math.round(toV) - v, Math.round(toUp) - up]);
	}

	/** The height in words: which way it went, and how far. */
	const height = $derived.by(() => {
		const up = brought.by[2];
		if (up === 0) return t('bring.level');
		const [blocks, metres] = [Math.abs(up), Math.abs(up) / 2];
		return t(up > 0 ? 'bring.up' : 'bring.down', { blocks: n(blocks), metres: n(metres) });
	});
</script>

<section>
	<Button variant="ghost" type="button" disabled={standing} onclick={() => onturn(1)}>{t('bring.turn')}</Button>
	<VectorInput
		label={t('bring.by')}
		axes={['X', 'Y', t('bring.height')]}
		values={brought.by}
		step={1}
		decimals={0}
		min={-FAR}
		max={FAR}
		onchange={moved}
		onreset={() => moved([0, 0, 0])}
		resetLabel={t('bring.by.reset')}
	/>
	<p>{height}</p>
	{#if footingOptions.length > 1}
		<div class="row">
			<span>{t('bring.footing')}</span>
			<Segmented options={footingOptions} value={brought.footing} label={t('bring.footing')} onselect={onmeet} />
		</div>
		{#if brought.footing === 'as_it_stood'}<p>{t('bring.stood')}</p>{/if}
	{/if}
	<Checkbox checked={brought.held} disabled={standing} onchange={onhold}>{t('bring.held')}</Checkbox>
	{#if brought.refusal}
		<Alert variant="info">{t(`refused.${brought.refusal}`)}</Alert>
	{/if}
	<div class="pair">
		<Button type="button" disabled={!brought.ready} loading={standing} onclick={onstand}>{t('bring.stand')}</Button>
		<Button variant="ghost" type="button" disabled={standing} onclick={ondrop}>{t('bring.drop')}</Button>
	</div>
	<p role="status">{t(brought.ready || brought.refusal ? 'bring.help' : 'bring.working')}</p>
</section>

<style>
	section {
		display: flex;
		flex-direction: column;
		gap: var(--sp-3);
		padding-top: var(--sp-3);
		border-top: var(--bw) solid var(--border);
	}
	.pair {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: var(--sp-2);
	}
	.row {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--sp-2);
		color: var(--text-muted);
	}
	p {
		color: var(--text-muted);
	}
</style>

<script lang="ts">
	import { Bar } from '$lib/ds';
	import { t } from '$lib/i18n';

	// A world's bar: its name, the place the body is at and the hour there,
	// and on a quiet second line the way it faces, how high and how fast. The
	// place is how people tell each other where they are: a click copies it.
	interface Props {
		/** The world's name; none while the world is being founded. */
		name?: string;
		/** Where the body is; null for one who would not have it said, or before the engine says it. */
		at: {
			place: string;
			/** The hour here, minutes past midnight; null on the moon, which keeps no clock. */
			hour_min: number | null;
			/** Clockwise from north, degrees; null at a pole. */
			bearing_deg: number | null;
			altitude_m: number;
			speed_mps: number;
		} | null;
	}

	let { name, at }: Props = $props();

	// A 24 hour clock, 00:00 to 23:59: digits, the same in every language.
	const hour = $derived(at === null || at.hour_min === null ? null : `${String(Math.floor(at.hour_min / 60)).padStart(2, '0')}:${String(at.hour_min % 60).padStart(2, '0')}`);

	// The compass point a bearing lands on, and the angle beside it. A rose has
	// sixteen points, so each is 22.5 degrees wide. A pole has no bearing.
	const facing = $derived.by(() => {
		const bearing_deg = at?.bearing_deg ?? null;
		if (bearing_deg === null) return t('engine.stats.atThePole');
		const rose = t('engine.compass.rose').split(',');
		const point = rose[Math.round(bearing_deg / 22.5) % rose.length];
		return `${point} ${t('engine.stats.degrees', { n: bearing_deg.toFixed(0) })}`;
	});

	/** The place was just copied: the line says so for a moment. */
	let copied = $state(false);
	let timer: ReturnType<typeof setTimeout> | undefined;

	async function copy() {
		if (!at) return;
		try {
			await navigator.clipboard.writeText(at.place);
		} catch {
			// a browser that refuses the clipboard: the address bar holds the place too
			return;
		}
		clearTimeout(timer);
		copied = true;
		timer = setTimeout(() => (copied = false), 1500);
	}
</script>

{#snippet quiet()}
	{#if at}
		<span title={t('engine.stats.facing')}>{facing}</span>
		<span title={t('engine.stats.altitude')}>{t('engine.stats.metres', { n: at.altitude_m.toFixed(1) })}</span>
		<span title={t('engine.stats.speed')}>{t('engine.stats.metresPerSecond', { n: at.speed_mps.toFixed(1) })}</span>
	{/if}
{/snippet}

{#if name || at}
	<Bar label={t('engine.where')} quiet={at ? quiet : undefined}>
		{#if name}<span data-name>{name}</span>{/if}
		{#if at}
			<button type="button" title={t('engine.place.copy')} aria-label="{t('engine.stats.place')} {at.place}. {t('engine.place.copy')}" onclick={copy}>
				{copied ? t('engine.place.copied') : at.place}
			</button>
			{#if hour !== null}
				<span title={t('engine.stats.hour')}>{hour}</span>
			{/if}
		{/if}
	</Bar>
{/if}

<style>
	button {
		min-width: 0;
		min-height: inherit;
		overflow: hidden;
		padding: 0;
		border: none;
		background: none;
		color: var(--text);
		font: inherit;
		text-overflow: ellipsis;
		cursor: copy;
	}
	button:hover {
		text-decoration: underline;
	}
	button:focus-visible {
		outline: var(--bw) solid var(--focus);
		outline-offset: var(--sp-1);
	}
</style>

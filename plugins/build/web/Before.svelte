<script lang="ts">
	import { Button, Dialog, Spinner } from '$lib/ds';
	import { moment } from '$lib/i18n';
	import type { SpaceBefore } from '$lib/plugins/plugin';
	import { t } from './words';

	// What a space was before its last sessions, each by its hour and its
	// picture, and to be that again.
	interface Props {
		open: boolean;
		/** Reads what it was. */
		read: () => Promise<readonly SpaceBefore[]>;
		/** Goes back to one. */
		onpick: (was: SpaceBefore) => void;
	}

	let { open = $bindable(), read, onpick }: Props = $props();

	let was = $state.raw<readonly (SpaceBefore & { src: string })[] | null>(null);
	let failed = $state(false);

	/** The addresses its pictures are shown at, let go when it closes. */
	let shown: string[] = [];

	$effect(() => {
		if (!open) return;
		[was, failed] = [null, false];
		let left = false;
		void (async () => {
			const all = await read();
			const pictures = await Promise.all(all.map((one) => one.picture()));
			if (left) return;
			was = all.map((one, at) => {
				const src = pictures[at] ? URL.createObjectURL(pictures[at]) : '';
				if (src) shown.push(src);
				return { ...one, src };
			});
		})().catch(() => (failed = true));
		return () => {
			left = true;
			for (const src of shown) URL.revokeObjectURL(src);
			shown = [];
		};
	});

	function words(saved: string): string {
		const { today, when } = moment(saved);
		return t(today ? 'space.before.today' : 'space.before.day', { when });
	}

	function pick(one: SpaceBefore) {
		open = false;
		onpick(one);
	}
</script>

<Dialog bind:open title={t('space.before')}>
	{#if failed}
		<p>{t('space.refused.unreachable')}</p>
	{:else if !was}
		<Spinner />
	{:else if !was.length}
		<p>{t('space.before.none')}</p>
	{:else}
		<p>{t('space.before.body')}</p>
		<ul>
			{#each was as one (one.id)}
				<li>
					{#if one.src}<img src={one.src} alt="" />{/if}
					<Button type="button" onclick={() => pick(one)}>{words(one.saved)}</Button>
				</li>
			{/each}
		</ul>
	{/if}
</Dialog>

<style>
	p {
		margin: 0;
	}
	ul {
		display: grid;
		grid-template-columns: repeat(auto-fit, minmax(min(100%, 12rem), 1fr));
		gap: var(--sp-4);
		margin: 0;
		padding: 0;
		list-style: none;
	}
	li {
		display: grid;
		align-content: end;
		gap: var(--sp-2);
	}
	img {
		display: block;
		width: 100%;
		aspect-ratio: 16 / 9;
		object-fit: cover;
		border: var(--bw) solid var(--border-strong);
	}
</style>

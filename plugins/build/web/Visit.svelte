<script lang="ts">
	import { whole } from '$lib/arriving';
	import { Alert, Bar, IconButton } from '$lib/ds';
	import { Refused } from '$lib/instance';
	import type { VisitProps } from '$lib/plugins/plugin';
	import { onMount } from 'svelte';
	import { filesOf, openFile, seeAlone } from './file';
	import { parseRefused, type Refusal } from './protocol';
	import { t } from './words';

	// A space its owner published, seen by anyone: opened as its cover shows
	// it, and walked. It is the page's bar, with its name and who published
	// it, and offers nothing that changes, copies or keeps it.
	let { seam, give, file, visit }: VisitProps = $props();

	let failed = $state<Refusal | null>(null);
	/** Whether it stopped being published with the person in it: they stay for as long as the page is open. */
	let left = $state(false);
	const author = $derived(visit.author.name || t('visit.someone'));

	onMount(async () => {
		try {
			const { along } = await openFile(seam, whole(file));
			for (const [name, held] of await filesOf(along)) give(name, held);
			await seeAlone(seam);
		} catch (error) {
			failed = parseRefused({ reason: error instanceof Refused ? error.code : 'damaged' }) ?? 'damaged';
		}
	});

	const look = async () => void (left ||= await visit.gone());
</script>

<svelte:window onfocus={look} />

<Bar label={visit.name}>
	<IconButton icon="chevron-left" label={t('visit.list')} href={visit.list} />
	<span data-name>{visit.name}</span>
	<span class="by" title={t('visit.by', { who: author })}>
		{#if visit.author.face}<img src={visit.author.face} alt="" referrerpolicy="no-referrer" />{/if}
		<span class="who">{author}</span>
	</span>
</Bar>
{#if failed}<div class="said"><Alert variant="info">{t(`refused.${failed}`)}</Alert></div>{/if}
{#if left}<p class="said" role="status">{t('visit.left')}</p>{/if}

<style>
	.by {
		display: inline-flex;
		align-items: center;
		gap: var(--sp-2);
		/* A long name of the space gives way to it, and never takes the row whole. */
		flex: none;
		max-width: 40%;
		color: var(--text-muted);
	}
	.who {
		overflow: hidden;
		text-overflow: ellipsis;
		white-space: nowrap;
	}
	img {
		flex: none;
		width: var(--sp-4);
		height: var(--sp-4);
		border-radius: 50%;
		object-fit: cover;
	}
	.said {
		box-sizing: border-box;
		max-width: var(--measure);
		margin: 0;
		background: var(--bg-overlay);
	}
	p.said {
		padding: var(--sp-2) var(--sp-3);
	}
</style>

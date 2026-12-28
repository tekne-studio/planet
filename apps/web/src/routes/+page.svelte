<script lang="ts">
	import { onMount } from 'svelte';
	import { goto } from '$app/navigation';
	import { takeAside, type Aside } from '$lib/aside';
	import { offered, wornAvatar } from '$lib/avatar';
	import type { Chosen } from '$lib/avatar-view';
	import { Button, Veil } from '$lib/ds';
	import { arrival, pass } from '$lib/door';
	import Found from '$lib/engine/Found.svelte';
	import Stage from '$lib/engine/Stage.svelte';
	import type { Level } from '$lib/engine/protocol';
	import { living } from '$lib/engine/settings';
	import { servedField } from '$lib/fields';
	import { t } from '$lib/i18n';
	import { about, enter, found, Refused, socket, stands, switchPlugin, type About, type Entered, type Link } from '$lib/instance';
	import { keep, kept } from '$lib/kept';
	import { fieldId, type Recipe } from '$lib/world';

	// The one page of a world. It asks the world what it is, passes through
	// mundos's door when there is one, and then shows one of three faces: the
	// world, the founding of a world that awaits its planet, to its admin, or
	// word that it is on its way, to everyone else.
	type Face = 'entering' | 'unreachable' | 'unfounded' | 'founding' | 'world';

	let face = $state<Face>('entering');
	let world = $state.raw<About>();
	let me = $state.raw<Entered>();
	/** The level the world gave this session after it entered. Apart from `me`, whose change opens the link again. */
	let granted = $state<Level | null>(null);
	const level = $derived(granted ?? me?.level ?? null);
	let avatar = $state<string | null>(null);
	let proof = $state('');
	/** What this person may do in the avatar view, in this page's memory alone. */
	let viewToken = $state<string | null>(null);
	/** What reads the person's spaces in the view they are brought from. In memory only, as the avatar view's. */
	let spacesToken = $state<string | null>(null);
	/** Back from a new entry asked for by the avatar view: its dialog opens again. */
	let choosesAvatar = $state(false);
	/** A build that was being kept as a space when the entry ran out: the keeping goes on. */
	let aside = $state.raw<Aside | null>(null);
	/** Where the field the recipe names is fetched from; null when this version lacks that ground. */
	let fieldPath = $state<string | null>(null);
	/** Why the last founding failed, as the server codes it. */
	let refused = $state('');
	let founding = $state(false);

	const link = $derived.by<Link | undefined>(() => {
		const key = me?.key ?? '';
		const door = world?.door ?? '';
		return {
			url: socket(key),
			files: world?.files ?? '/files',
			// The socket opens for a key the server holds. Past its life the
			// page goes through the door for a new one.
			again: async () => {
				if (key && door && !(await stands(key))) leave();
			}
		};
	});
	const signIn = $derived(world?.door && level === 'anonymous' ? leave : undefined);
	// Which plugins are on is the admin's to say. The world tells everyone
	// here over the socket, so nothing is kept from the answer.
	const switchIt = $derived(
		level === 'admin'
			? async (name: string, on: boolean) => {
					try {
						await switchPlugin(name, on, me?.key ?? '');
					} catch (err) {
						// A key past its life: through the door for a new one.
						if (err instanceof Refused && err.code === 'key') leave();
					}
				}
			: undefined
	);

	onMount(() => {
		arrive();
	});

	async function arrive() {
		try {
			const here = await about();
			let identity = '';
			world = here;
			if (here.door) {
				const came = arrival();
				if (!came) return leave();
				identity = came.identity;
				viewToken = came.view;
				spacesToken = came.spaces;
				choosesAvatar = reopens();
				// For one who came back with no spaces, it goes on waiting.
				if (spacesToken) aside = await takeAside();
				// The token leaves the address bar, and the address the page
				// left with comes back: the place, or a planet being chosen.
				await goto(came.address, { replaceState: true, keepFocus: true, noScroll: true });
			}
			const [entered, offer] = await Promise.all([enter(identity), offered()]);
			me = entered;
			avatar = wornAvatar(entered.avatar, offer);
			await show(here);
		} catch {
			face = 'unreachable';
		}
	}

	/** Through mundos's door, where one is. The view's token is asked for where there is a view. */
	function leave() {
		if (world?.door) pass(world.door, { view: world.avatar_view !== '', spaces: world.spaces_view !== '' });
	}

	const REOPEN = 'planet.avatars';

	function enterAgain() {
		try {
			sessionStorage.setItem(REOPEN, '1');
		} catch {
			// storage blocked: the dialog stays closed on the way back
		}
		leave();
	}

	function reopens(): boolean {
		try {
			const asked = sessionStorage.getItem(REOPEN) !== null;
			sessionStorage.removeItem(REOPEN);
			return asked;
		} catch {
			return false;
		}
	}

	// One of the version's is this browser's to keep for the next visit,
	// unless the account wears its own; a URL is mundos's to keep.
	function choose(chosen: Chosen) {
		({ avatar, proof } = chosen);
		if (chosen.avatar && !chosen.proof && !me?.avatar) keep('avatar', chosen.avatar);
	}

	async function show(here: About) {
		world = here;
		if (!here.recipe) {
			face = level === 'admin' ? 'founding' : 'unfounded';
			return;
		}
		fieldPath = await servedField(fieldId(here.recipe));
		face = 'world';
	}

	async function foundWith(recipe: Recipe) {
		refused = '';
		founding = true;
		try {
			const made = await found(recipe, me?.key ?? '');
			// The candidate's address was the founding's: the world's own is bare.
			await goto('/', { replaceState: true });
			await show(made);
		} catch (err) {
			const code = err instanceof Refused ? err.code : 'unreachable';
			// Someone founded it first: this is that world now.
			if (code === 'founded') await arrive();
			else if (code === 'key' && world?.door) leave();
			else refused = code;
		} finally {
			founding = false;
		}
	}
</script>

<svelte:head>
	<title>{world?.name || t('common.appName')}</title>
</svelte:head>

{#if face === 'world' && world?.recipe && me}
	<Stage
		title={world.name || t('common.appName')}
		recipe={world.recipe}
		fieldPath={fieldPath ?? undefined}
		{avatar}
		name={me.name || (kept('name') ?? '')}
		{proof}
		avatarView={{ address: world.avatar_view, token: viewToken }}
		spacesView={{ address: world.spaces_view, token: spacesToken }}
		onspacesexpired={leave}
		{aside}
		onavatar={choose}
		onavatarexpired={enterAgain}
		{choosesAvatar}
		{link}
		{level}
		onlevel={(next) => (granted = next)}
		key={me.key}
		account={me.key !== ''}
		onsignin={signIn}
		onswitch={switchIt}
		version={world.version}
		life={living(world.plugins)}
	/>
{:else if face === 'founding'}
	<Found {avatar} {proof} onavatar={choose} version={world?.version} error={refused} {founding} onfound={foundWith} />
{:else}
	{#snippet door()}
		<Button onclick={signIn}>{t('door.signIn')}</Button>
	{/snippet}
	<!-- The world's ground, before the engine draws on it: the first screen
	     and the engine's own waits are one veil, so nothing jumps when the
	     stage mounts. -->
	<div class="ground">
		{#if face === 'entering'}
			<Veil busy word={t('common.loading')} />
		{:else if face === 'unfounded'}
			<Veil word={t('world.unfounded.title')} lede={t('world.unfounded.lede')} children={signIn ? door : undefined} />
		{:else}
			<Veil word={t('error.unavailable.title')} lede={t('error.unreachable')}>
				<Button onclick={() => location.reload()}>{t('error.retry')}</Button>
			</Veil>
		{/if}
	</div>
{/if}

<style>
	.ground {
		position: fixed;
		inset: 0;
		background: var(--bg-inset);
	}
</style>

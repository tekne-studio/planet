<script lang="ts">
	import type { LayerProps } from '$lib/plugins/plugin';
	import Caption from './Caption.svelte';
	import Drop from './Drop.svelte';
	import { games } from '$lib/games';
	import Panel from './Panel.svelte';
	import { parseHand, parseLandmarks, parseNear, parsePicked, parseRefused, parseReset, parseViewing, type Edge, type Finish, type Item, type LandmarkOne, type Mode, type NearOne, type Picked, type Refusal, type Resetting, type Viewing } from './protocol';
	import Reset from './Reset.svelte';

	// Items over the world: what the plugin says is in hand, which part is
	// picked and how it stands, and why it last refused. A front end only:
	// it shows those and asks for others, and what a click places and a
	// drag moves is the plugin's crate's. The menu is open while the plugin
	// says it is editing, from its button or from a key. The chart, the
	// landmarks of the world, is anyone's: a line travels there through the
	// engine's own `travel`, the passage a portal takes; a star on a line makes
	// it a favourite and a house makes it the home, the world's to keep for
	// an account and the engine's to hand this browser for a visitor. While
	// a touch screen plays a game, the game has the glass: the menu and its
	// buttons wait for the controls to come back. Start held at a cabinet
	// fills a ring over the game until it starts over.
	let { seam, builds: builder, palette, lent, touch, alone }: LayerProps = $props();

	let editing = $state(false);
	let item = $state<Item | null>(null);
	let mode = $state<Mode>('move');
	let picked = $state<Picked | null>(null);
	/** The part picked as it stood when it was picked: what reset goes back to. */
	let origin = $state<Picked | null>(null);
	let paint = $state(0);
	let finish = $state<Finish>('matte');
	let edge = $state<Edge>('none');
	let refused = $state<Refusal | null>(null);
	let resetting = $state<Resetting | null>(null);
	/** The picture viewed whole, while one is. */
	let viewing = $state.raw<Viewing | null>(null);
	/** Whether the list of what is near is open, and what it says. */
	let listing = $state(false);
	let near = $state<NearOne[]>([]);
	/** Whether the chart is open, what it says, and what its search holds. */
	let charting = $state(false);
	let landmarks = $state<LandmarkOne[]>([]);
	let typed = $state('');
	/** The search took the keys and the pointer from the world: closing the chart hands them back. */
	let released = false;

	// The engine learns the games this version ships, by name, once: the
	// next cabinet starts on the first.
	$effect(() => {
		void games().then((shipped) => {
			if (shipped.length) seam.command('games', { games: shipped.map(({ name, cart }) => ({ name, cart })) });
		});
	});

	// Open, the chart is asked for at once and then every two seconds:
	// others place, and the body moves.
	$effect(() => {
		if (!charting) return;
		seam.command('chart');
		const every = setInterval(() => seam.command('chart'), 2000);
		return () => clearInterval(every);
	});

	// Open, the list is asked for at once and then every second: the body
	// moves and others place.
	$effect(() => {
		if (!listing) return;
		seam.command('list');
		const every = setInterval(() => seam.command('list'), 1000);
		return () => clearInterval(every);
	});

	$effect(() => {
		const stop = seam.listen((kind, event) => {
			if (kind === 'hand') {
				const hand = parseHand(event);
				if (hand) ({ editing, item, mode, paint, finish, edge } = hand);
			} else if (kind === 'picked') {
				picked = parsePicked(event);
				if (picked?.id !== origin?.id) origin = picked;
			}
			else if (kind === 'refused') refused = parseRefused(event);
			else if (kind === 'near') near = parseNear(event) ?? near;
			else if (kind === 'landmarks') landmarks = parseLandmarks(event) ?? landmarks;
			else if (kind === 'reset') resetting = parseReset(event);
			else if (kind === 'viewing') viewing = parseViewing(event);
		});
		// What is in hand was said before this layer listened: ask for it.
		seam.command('state');
		return stop;
	});

	function ask(kind: string, body?: Record<string, unknown>) {
		refused = null;
		seam.command(kind, body);
	}

	function chart(on: boolean) {
		charting = on;
		if (on) return;
		typed = '';
		if (released) seam.take();
		released = false;
	}
</script>

{#if builder}
	<Drop {seam} {picked} />
{/if}
{#if resetting}
	<Reset {resetting} />
{/if}
<!-- Seen close, the name gives way to the picture. -->
{#if viewing?.name && viewing.near <= 1}
	<Caption name={viewing.name} at={viewing.at} />
{/if}
{#if !(lent && touch)}
	<Panel
		{builder}
		{alone}
		{editing}
		{item}
		{mode}
		{picked}
		{origin}
		{paint}
		{finish}
		{edge}
		{palette}
		{refused}
		{seam}
		{listing}
		{near}
		{charting}
		{landmarks}
		{typed}
		onlist={(on) => {
			listing = on;
			if (on && !editing) ask('edit', { on: true });
		}}
		onchart={chart}
		ongo={(place) => {
			chart(false);
			seam.core({ type: 'travel', place });
		}}
		onsearch={(next) => (typed = next)}
		onrelease={() => {
			released = true;
			seam.release();
		}}
		onfavour={(id, on) => seam.command('favour', { id, on })}
		onhome={(id) => seam.command('home', { id })}
		onadd={() => item && ask('take', { item, ahead: true })}
		onclose={() => {
			chart(false);
			listing = false;
			if (editing) ask('edit', { on: false });
		}}
		onpick={(id) => ask('pick', { id })}
		onedit={(on) => {
			if (!on) listing = false;
			ask('edit', { on });
		}}
		ontake={(next) => ask('take', { item: next })}
		onmode={(next) => ask('mode', { mode: next })}
		onset={(set) => ask('set', set)}
		onduplicate={() => ask('duplicate')}
		onremove={() => ask('remove')}
		onpaint={(next) => ask('paint', { paint: next })}
		onfinish={(next) => ask('finish', { finish: next })}
		onedge={(next) => ask('edge', { edge: next })}
	/>
{/if}

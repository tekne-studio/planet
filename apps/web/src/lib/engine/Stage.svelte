<script lang="ts">
	import type { Snippet } from 'svelte';
	import { Badge, Button, Icon, IconButton, Input, Panel, Side, Spinner } from '$lib/ds';
	import { setAside, type Aside } from '$lib/aside';
	import { bring, download, give, isAsset, isHeld, lengthOf, upload } from '$lib/files';
	import { t } from '$lib/i18n';
	import { Refused, builds, type Link } from '$lib/instance';
	import { forget, keep, keeps, kept } from '$lib/kept';
	import { plugins } from '$lib/plugins';
	import { touch, visible } from '$lib/touch.svelte';
	import type { Recipe } from '$lib/world';
	import { onMount } from 'svelte';
	import { replaceState } from '$app/navigation';
	import { Frame } from './frame.svelte';
	import { Preferences } from './preferences.svelte';
	import ActingDrawn from './Acting.svelte';
	import { ended } from './ended.svelte';
	import EngineView from './EngineView.svelte';
	import Gone from './Gone.svelte';
	import Graphics from './Graphics.svelte';
	import Readout from './Readout.svelte';
	import Help from './Help.svelte';
	import Labels from './Labels.svelte';
	import Waiting from './Waiting.svelte';
	import Markers from './Markers.svelte';
	import Nametags from './Nametags.svelte';
	import Settings from './Settings.svelte';
	import Top from './Top.svelte';
	import Touch from './Touch.svelte';
	import WorldBar from './WorldBar.svelte';
	import { covers } from './judge';
	import { wholeOf } from '$lib/spaces-view';
	import Buttons from './Buttons.svelte';
	import type { Brought, Headed, Keeping, Switched } from '$lib/plugins/plugin';
	import {
		isPluginEvent,
		lifeLine,
		loadEngine,
		NAME_CHARS,
		type Label,
		type Waiting as WaitingGame,
		type Marker,
		type MarkerAt,
		type Effects,
		type EngineEvent,
		type Level,
		type PeerInfo,
		type Pet,
		type PluginEvent,
		type PluginOn,
		type SessionStatus
	} from './index';
	import { hiddenMarkers, living, loudnessDefaults, matching } from './settings';
	import type { Chosen } from '$lib/avatar-view';
	import Avatars from './Avatars.svelte';
	import Spaces from './Spaces.svelte';
	import type { Facts } from './facts';
	import { askGraphics, askMachine, classify, gpuKey, weak, type Graphics as Said, type Machine } from './machine';
	import { choices, drafted, newGpu, opens, pressing, readGpu, type Draft, type Gpu, type Last, type Start, type Why } from './start';
	import { lastStart, Started } from './started.svelte';
	import { answered, readFlags } from './flags';
	import { who } from './who';

	// The full viewport engine and what floats over it: what a world and the
	// founding screen share. Across the top `Top`: the plugins' tools on the
	// left, the world's bar in the middle, and on the right who is here, the
	// avatar and the settings. What each opens stands under its own side
	// (`Side`), one at a time (`Frame`); the help takes the middle. Its button is in the bottom left corner, and with the
	// page's own on a touch screen. The page may bring a panel of its own, in
	// the top left corner, where there are no tools yet. A touch screen
	// walks, looks, jumps and flies: the stick and the buttons of `Touch`,
	// which wait while a panel lies over them, and no building offered to any
	// plugin, whatever the level; and the stage keeps to what the phone's
	// keyboard leaves in view (`visible`). While the controls are lent, a
	// holder's `Pad` takes the thumbs' place, the row across the top waits,
	// and the part the pad leaves clear goes to the engine, for the game
	// played.
	interface Props {
		title: string;
		recipe: Recipe | null;
		/** Where to fetch the field the recipe names, when it names one. */
		fieldPath?: string;
		/** Asset path of the visitor's avatar, from the page load. */
		avatar: string | null;
		/** What lets them wear it, when it was chosen in the avatar view. */
		proof?: string;
		/** Where an avatar is chosen: the page to frame, empty for none, and what the person may do in it. */
		avatarView?: { address: string; token: string | null };
		/** Where a space of the person's is brought from: the page to frame, empty for none, and what reads their spaces there; null for one who may bring none. */
		spacesView?: { address: string; token: string | null };
		/** What reads the person's spaces ran out: they are to enter again. */
		onspacesexpired?: () => void;
		/** The page came back from that entry with a build that was being kept: the keeping goes on. */
		aside?: Aside | null;
		/** An avatar was chosen. The page keeps it, and hands it back as `avatar` and `proof`. */
		onavatar: (chosen: Chosen) => void;
		/** What the person may do in the avatar view ran out: they are to enter again. */
		onavatarexpired?: () => void;
		/** The page came back from that entry: the choice opens again. */
		choosesAvatar?: boolean;
		/** What this person is called, from the page load. Empty when nobody said. */
		name?: string;
		/** The world's socket, when this is a world other people can be in. */
		link?: Link;
		/** What the world said this person may do. Null in the offline preview, with no world to ask. */
		level?: Level | null;
		/** The page's key, which a file a plugin sends to the world rides with. Empty for a visitor. */
		key?: string;
		/** The name is an account's, as mundos signed it: shown, never edited here. */
		account?: boolean;
		/** Goes to mundos's door to sign in. Present for a visitor of a hosted world. */
		onsignin?: () => void;
		/** The world says this session may do more, or less, from here on. */
		onlevel?: (level: Level) => void;
		/** Turns a plugin on or off for this world. Present for its admin. */
		onswitch?: (name: string, on: boolean) => Promise<void>;
		/** Called once the engine reports which generator version it runs. */
		onready?: (generatorVersion: number) => void;
		/** The engine's version, as the world serves it. */
		version?: string;
		/**
		 * Whether the world has life, as the page read the world before the
		 * start: what the dialog goes by until the world states it. Absent
		 * where no world speaks, as in the founding's preview, which has none.
		 */
		life?: boolean;
		/** The page's own top of the panel, when it has one. */
		children?: Snippet;
	}

	let {
		title,
		recipe,
		fieldPath,
		avatar,
		proof = '',
		avatarView = { address: '', token: null },
		spacesView = { address: '', token: null },
		onspacesexpired,
		aside = null,
		onavatar,
		onavatarexpired,
		choosesAvatar = false,
		name = '',
		link,
		level = null,
		key = '',
		account = false,
		onsignin,
		onlevel,
		onswitch,
		onready,
		version,
		life = false,
		children
	}: Props = $props();

	// A visitor's name, edited where it is shown. The engine hears it at once,
	// so the world does too, and this browser keeps it for the next visit.
	// The page's name is the starting point only: from here on it is edited.
	// svelte-ignore state_referenced_locally
	let myName = $state(name);
	let editing = $state(false);
	let draft = $state('');
	let nameInput: HTMLInputElement | undefined = $state();

	function editName() {
		draft = myName;
		editing = true;
		requestAnimationFrame(() => nameInput?.select());
	}

	function keepName() {
		if (!editing) return;
		editing = false;
		const next = [...draft.split(/\s+/).filter(Boolean).join(' ')].slice(0, NAME_CHARS).join('').trim();
		if (next === myName) return;
		myName = next;
		keep('name', next);
	}

	function onNameKey(event: KeyboardEvent) {
		if (event.key === 'Enter') {
			event.preventDefault();
			keepName();
		} else if (event.key === 'Escape') {
			event.preventDefault();
			editing = false;
		}
	}

	let view = $state<ReturnType<typeof EngineView>>();
	/** How long the world's day is, as the engine last said it. */
	let day = $state<Extract<EngineEvent, { type: 'day' }>>();
	let session = $state<SessionStatus>('offline');
	/** This client's own session in the world, while online. */
	let me = $state<number | null>(null);
	let peers = $state<PeerInfo[]>([]);
	let labels = $state.raw<Label[]>([]);
	/** The games held for this player, where each is on the screen. */
	let waiting = $state.raw<WaitingGame[]>([]);
	/** What the plugins point out, and where each shown is for the eye, as the engine last said. */
	let markers = $state.raw<Marker[]>([]);
	let markersAt = $state.raw<MarkerAt[]>([]);
	/** Whether this session builds here: a level that builds, on a screen that is no touch screen. */
	const building = $derived(builds(level) && !touch.current);

	// Plugins: the engine says which are on, the ones the world speaks at the
	// version this build does, and each of them gets a layer over the world
	// and the seam under its own name. Null until it first says.
	let spoken = $state.raw<PluginOn[] | null>(null);
	const isOn = (name: string) => spoken?.some((on) => on.name === name) ?? false;
	const mounted = $derived(plugins.filter((plugin) => isOn(plugin.name)));
	// A link that drops takes every plugin off until it is back. What a person
	// had open over the world stays open meanwhile: the layers are those of
	// the last world said.
	let met = $state(false);
	let layered = $state.raw<PluginOn[]>([]);
	const layersOn = $derived(plugins.filter((plugin) => layered.some((on) => on.name === plugin.name)));
	/** The world answered and no longer does. The view tries it again by itself, and one updated says so over everything. */
	const away = $derived(met && session !== 'online' && session !== 'outdated');
	/** Said once it lasted: a link that comes right back is nobody's concern. */
	let awaySaid = $state(false);
	$effect(() => {
		if (!away) return;
		const lasting = setTimeout(() => (awaySaid = true), 2000);
		return () => {
			clearTimeout(lasting);
			awaySaid = false;
		};
	});
	/** The role this session was just given in the place of another, said for a while. */
	let role = $state<Level | null>(null);
	let roleGoes: ReturnType<typeof setTimeout> | undefined;
	function nowIs(next: Level) {
		// A change that alters nothing of what is done here is nobody's concern.
		const says = builds(next) || builds(level);
		onlevel?.(next);
		if (!says) return;
		clearTimeout(roleGoes);
		role = next;
		roleGoes = setTimeout(() => (role = null), 8000);
	}
	$effect(() => () => clearTimeout(roleGoes));
	/** Whether the world has life: as the page read it before the start, then as the world states it, live. */
	const lifeOn = $derived(spoken ? living(spoken) : life);
	// What a world's admin switches: the life of a world, a system of the
	// core, then the plugins. The world says which are on, for both alike.
	const switched: readonly Switched[] = [{ name: lifeLine, label: () => t('engine.life') }, ...plugins];

	const frame = new Frame(
		{
			command: (command) => view?.command(command),
			release: () => view?.release(),
			take: () => view?.take()
		},
		{
			upload: (file) => upload(file, key),
			bring: (asset, pass) => (isAsset(asset) ? bring(asset, pass, key) : Promise.reject(new Refused('kind'))),
			read: (asset) => readFile(asset),
			length: (asset) => (isAsset(asset) ? lengthOf(asset, link?.files ?? '/files') : Promise.reject(new Refused('unreachable'))),
			holds: (asset) => (isAsset(asset) && link ? isHeld(asset) : Promise.reject(new Refused('unreachable'))),
			cover: covers((cart) => (link ? download(cart, link.files) : Promise.reject(new Refused('unreachable')))),
			space: bringSpace,
			keep: keepSpace
		},
		{
			online: () => session === 'online',
			dropped: () => met && session !== 'online',
			alone: () => false,
			visits: () => false,
			me: () => me,
			builds: () => building,
			spaces: () => spacesView.address !== '' && spacesView.token !== null,
			peers: () => peers
		}
	);
	const acting = frame.acting;
	/** A touch screen's pad stands in for the world's thumbs while the controls are lent, leaving among its buttons. */
	const pad = $derived(touch.current && acting.lent);

	/** Whether the buttons over the world show: while the controls are the body's own, and on a touch screen while no panel lies there. */
	const buttons = $derived(!acting.lent && !(touch.current && frame.open));

	// Switching a plugin is the admin's, and the world answers with its
	// statement: the box follows what the world says, never the click.
	let switching = $state<string | null>(null);

	async function turn(plugin: string, on: boolean) {
		switching = plugin;
		try {
			await onswitch?.(plugin, on);
		} finally {
			switching = null;
		}
	}

	// So is the day, and the world answers with the day: the one it took, or
	// the one in force and why not. Until then no other length is asked.
	let choosing = $state(false);

	function chooseDay(minutes: number) {
		choosing = true;
		view?.command({ type: 'set_day', minutes });
	}

	// The address bar is where you are. What this page writes there as you
	// move is where you already stand; what a hand puts there is somewhere to
	// go: the link that brought you here, or a place pasted over it. The
	// browser's own `hashchange` says the second and nothing else: the
	// page's `replaceState` never fires it, and nor does a rerun of the
	// loads, which hands `page.url` the hash of the last navigation, the
	// link's, long after the body walked away. A new object each time makes
	// the same place pasted twice two requests. The engine view walks there
	// once it stands in the world this page asked for.
	/** The last pose this page wrote, so standing still writes nothing. */
	const own = { pose: '' };
	let arrival = $state<{ place: string } | null>(null);

	onMount(() => {
		const read = () => {
			const place = location.hash.slice(1);
			arrival = place && place !== own.pose ? { place } : null;
		};
		read();
		addEventListener('hashchange', read);
		return () => removeEventListener('hashchange', read);
	});

	// Replaced and never pushed: the back button is the way out of the world,
	// not a trail of every step taken in it.
	$effect(() => {
		const pose = frame.stats?.pose;
		if (!pose || pose === own.pose) return;
		own.pose = pose;
		replaceState(`#${pose}`, {});
	});

	// How the picture is made belongs to the machine, not to the account: a
	// phone and a desktop want different answers. It stays in this browser:
	// the effects asked, the preset last picked, which gives each knob its
	// default, the knobs as last set off the presets, which Custom returns
	// to, and the GPU asked. Until a choice is kept, a touch screen and
	// graphics that may be light start on the light picture, any other on
	// High. Before the engine starts, the graphics dialog asks when the start
	// calls for it (start.ts), and its answer is kept as the panel keeps it.
	// The browser is asked of the graphics where they bear on the start or a
	// list shows them, and of the rest of the machine only for a list.
	const flags = readFlags(location.search);
	const chosen = new Preferences(flags.readout);
	onMount(() => chosen.read());
	/** What the engine says is in force. */
	let effects = $state<Effects>();
	/** How the engine is asked for a GPU, as this browser keeps it. */
	let gpu = $state<Gpu>(readGpu(kept('gpu')));

	/** How the last start in this browser ended, as this page found it, read once. */
	let last = $state<Last>('none');
	const reading = lastStart();
	/** What the browser said of the graphics, and of the rest of the machine: each asked once. */
	let said = $state.raw<Said | null>(null);
	let described = $state.raw<Machine | null>(null);
	let asking: Promise<Said> | undefined;
	let describing = false;
	/** The graphics dialog, while it is open, over what starts or runs (`now`); `answer` goes on with a start waiting on it. */
	let dialog = $state<{ why: Why | null; now: Effects; draft: Draft; running: boolean } | null>(null);
	let answer: (() => void) | null = null;

	/** How the engine starts, made once the page is mounted; a new one, on a fresh canvas, for each attempt. */
	let start = $state<Promise<Start>>();
	let started = $state.raw(new Started());
	let attempt = $state(0);
	onMount(() => {
		start = prepare(false);
	});

	/** What the browser says of the graphics, asked once, for the adapter and the road kept. */
	function sayGraphics(): Promise<Said> {
		return (asking ??= askGraphics(gpu).then((answer) => (said = answer)));
	}

	/** What the browser says of the rest of the machine, asked once a list shows it. */
	function describe() {
		void sayGraphics();
		if (describing) return;
		describing = true;
		void askMachine().then((answer) => (described = answer));
	}

	/**
	 * What the engine starts with: what this browser kept, asked first in the
	 * graphics dialog when the engine refused it (`failed`), the last start
	 * was never steady, the address says `safe`, or the graphics may be light
	 * and were never asked of. A pressing dialog opens without waiting on
	 * the graphics; a touch screen, which starts light, asks them nothing.
	 */
	async function prepare(failed: boolean): Promise<Start> {
		const loading = loadEngine();
		last = await reading;
		const pressed = pressing({ failed, last, safe: flags.safe });
		const asked = touch.current && !pressed ? null : sayGraphics();
		const presets = (await loading)?.presets();
		if (!presets) return { ...gpu, paint: chosen.readout };
		const graphics = pressed ? said : await asked;
		const family = graphics && classify(graphics);
		const effects = chosen.start(presets, touch.current || (family !== null && weak(family)));
		const why = opens({
			failed,
			last,
			safe: flags.safe,
			touch: touch.current,
			family,
			asked: graphics !== null && kept('asked') === gpuKey(graphics),
			keeps: keeps()
		});
		if (why) await new Promise<void>((done) => openGraphics(why, done));
		return { ...gpu, effects: chosen.wanted ?? effects, paint: chosen.readout };
	}

	/** Opens the graphics dialog: before a start, `done` goes on with it; from Settings, it is left alone. */
	function openGraphics(why: Why | null, done?: () => void) {
		const { presets, wanted } = chosen;
		if (!presets || !wanted) return;
		answer = done ?? null;
		dialog = { why, now: wanted, draft: drafted(why, wanted, presets, gpu), running: !done };
		void sayGraphics();
	}

	/**
	 * The dialog answered: the picture kept as the panel keeps it, this GPU
	 * asked of, the GPU kept, `safe` gone from the address, an unsteady last
	 * start taken as answered, so only a new one asks again. A new GPU for an
	 * engine that runs reloads the page; before a start, the start goes on.
	 */
	function answerGraphics(draft: Draft) {
		const asked = dialog;
		dialog = null;
		if (asked?.why === 'unsteady') forget('start');
		if (chosen.presets && asked) {
			const keptAs = asked.why === 'failed' ? 'refused' : chosen.pictureKept ? 'kept' : 'none';
			for (const choice of choices(asked.now, draft, chosen.presets, keptAs, lifeOn)) {
				if ('pick' in choice) chosen.pick(choice.pick);
				else chosen.choose(choice.choose);
			}
		}
		const moved = newGpu(gpu, draft.gpu);
		if (moved) {
			gpu = draft.gpu;
			keep('gpu', JSON.stringify(draft.gpu));
			// Another power may be another GPU: the one kept now is the one asked of.
			asking = askGraphics(gpu).then((answer) => (said = answer));
		}
		const keyed = asking?.then((graphics) => keep('asked', gpuKey(graphics)));
		if (flags.safe) replaceState(`${location.pathname}${answered(location.search)}${location.hash}`, {});
		if (asked?.running && moved) return void keyed?.then(() => location.reload());
		answer?.();
		answer = null;
	}

	/**
	 * The engine refused the start: the dialog says so with the failed start
	 * still in its list, and the next start, once answered, is a fresh canvas.
	 */
	async function retry() {
		const next = prepare(true);
		await next;
		started = new Started();
		start = next;
		attempt += 1;
	}

	/** Everything the page knows of the machine and its start: the dialog's list and the readout's. */
	const facts = $derived<Facts>({
		version: version ?? null,
		host: location.host,
		graphics: said,
		machine: described,
		last,
		kept: {
			picture: chosen.pictureKept && chosen.presets && chosen.wanted ? (matching(chosen.wanted, chosen.presets) ?? 'custom') : null,
			effects: chosen.pictureKept ? (chosen.wanted ?? null) : null,
			gpu: newGpu({}, gpu) ? gpu : null,
			key: said ? gpuKey(said) : null
		},
		said: flags.said,
		touch: touch.current,
		start: started
	});

	// The markers hidden: undefined until the game is read, so the engine
	// hears the kept choice first.
	const hidden = $derived(chosen.gameRead ? hiddenMarkers(chosen.game) : undefined);

	$effect(() => {
		if (chosen.readout) describe();
	});

	function onKey(event: KeyboardEvent) {
		// A dialog has the keys while it is open.
		if (dialog || dressing || visiting || ended.is) return;
		frame.key(event);
	}

	function receive(event: EngineEvent | PluginEvent) {
		frame.hear(event);
		if (isPluginEvent(event)) return;
		if (event.type === 'ready') onready?.(event.generator_version);
		else if (event.type === 'day') {
			day = event;
			choosing = false;
		} else if (event.type === 'session') {
			session = event.status;
			met ||= session === 'online';
			// An ask on its way went with the link.
			if (session !== 'online') choosing = false;
			me = event.session;
			if (session === 'online' && event.level && level && event.level !== level) nowIs(event.level);
		} else if (event.type === 'peers') peers = event.peers;
		else if (event.type === 'statement') {
			spoken = event.plugins;
			if (!met || session === 'online') layered = event.plugins;
		}
		else if (event.type === 'labels') labels = event.labels;
		else if (event.type === 'waiting') waiting = event.waiting;
		else if (event.type === 'markers_changed') markers = event.markers;
		else if (event.type === 'markers_at') markersAt = event.at;
		else if (event.type === 'effects_changed') effects = event.effects;
		else if (event.type === 'pet') hearPet(event.pet);
		else if (event.type === 'whistled') whistled(event.answered, event.coming_s);
		else if (event.type === 'avatar_changed') {
			fetching = event.path !== null && !event.worn;
			worn = event.path ?? '';
		}
	}

	/** This body's pet, as the engine last said; and the name being given it, while one is asked. */
	let pet = $state.raw<Pet | null>(null);
	let petName = $state('');
	/** A pet just tamed is asked its name once; set aside, it is asked again on the next. */
	let naming = $state(false);
	/** Said for a few seconds after a whistle: the pet answered from past earshot and is on its way, or it is too far to answer. */
	let coming = $state(false);
	let tooFar = $state(false);
	let comingTimer: ReturnType<typeof setTimeout> | undefined;

	function hearPet(next: Pet | null) {
		if (next?.number !== pet?.number && next?.name === '') ask();
		pet = next;
		if (pet?.name) naming = false;
	}

	/** The name field, while one is asked; it has the keyboard the moment it opens. */
	let nameField = $state<HTMLInputElement>();
	/** The key that tamed is still held as the field opens: its repeats are no name. */
	let held = false;

	function ask() {
		naming = true;
		held = true;
		view?.release();
	}

	$effect(() => {
		nameField?.focus();
	});

	/**
	 * Enter keeps the name typed, and with none typed keeps the pet unnamed, as Escape does. Either way the world has the keys back; after Enter the pointer too, since the browser takes Enter as a gesture and Escape never.
	 */
	function nameKey(event: KeyboardEvent) {
		if (event.repeat && held) return event.preventDefault();
		held = false;
		const unnamed = event.key === 'Enter' && !petName.trim();
		if (event.key !== 'Escape' && !unnamed) return;
		event.preventDefault();
		closeNaming();
	}

	function closeNaming() {
		naming = false;
		petName = '';
		view?.take();
	}

	/** What the whistle's answer says: on its way from past earshot until it comes into sight, or too far, for a few seconds. */
	function whistled(answered: boolean, coming_s: number) {
		clearTimeout(comingTimer);
		tooFar = !answered;
		coming = answered && coming_s > 0;
		if (coming || tooFar)
			comingTimer = setTimeout(
				() => {
					coming = false;
					tooFar = false;
				},
				Math.max(coming_s * 1000, 3000)
			);
	}

	function namePet(event: SubmitEvent) {
		event.preventDefault();
		const name = petName.trim();
		if (!name) return;
		view?.command({ type: 'name_pet', name });
		closeNaming();
	}

	/** An avatar is on its way: the body stays as it was until it lands. */
	let fetching = $state(false);
	/** The avatar this body is in, or on its way into: the one it enters with, until the engine says another. */
	// svelte-ignore state_referenced_locally
	let worn = $state(avatar ?? '');
	/** The choice of an avatar is open, over the world. */
	// svelte-ignore state_referenced_locally
	let dressing = $state(choosesAvatar);

	/** What a visit to the person's spaces ends with: one brought, a file in place of one kept, or neither. */
	type FromVisit = Brought | 'file' | null;
	/** A plugin sent the person to their spaces: the latest format it reads, what is to be kept, and who waits. */
	type Visit = { format: number; keep: Keeping | null; began: string | null; done: (from: FromVisit) => void };
	// svelte-ignore state_referenced_locally
	let visiting = $state.raw<Visit | null>(
		// The plugin that asked went with the page before: a file asked for in its place is given here.
		aside && { format: aside.format, keep: aside, began: aside.who, done: (from) => from === 'file' && giveWhole(aside) }
	);

	/** The visits whose view is still there: the one open, and those left with a build still on its way. */
	// svelte-ignore state_referenced_locally
	let visits = $state.raw<Visit[]>(visiting ? [visiting] : []);

	/** Opens the page of the person's spaces: to bring one, or to keep a build as one. */
	function visitSpaces(format: number, keep: Keeping | null): Promise<FromVisit> {
		if (visiting) return Promise.resolve(null);
		frame.show(null);
		view?.release();
		return new Promise((done) => {
			visiting = { format, keep, began: null, done };
			visits = [...visits, visiting];
		});
	}

	async function bringSpace(format: number): Promise<Brought | null> {
		const from = await visitSpaces(format, null);
		return from === 'file' ? null : from;
	}

	/** A file the world holds, wherever it has them read from. */
	const readFile = (asset: string) => (isAsset(asset) ? download(asset, link?.files ?? '/files') : Promise.reject(new Refused('unreachable')));
	const readNamed = (name: string) => readFile(`asset://${name}`);

	/** A build given as a file, whole. One the world does not give is not given. */
	async function giveWhole(build: Headed) {
		const file = await wholeOf(build, readNamed).catch(() => null);
		if (file) give(file, `${title}.build`);
	}

	async function keepSpace(build: Headed, format: number): Promise<boolean> {
		// Seen as it is now, before a dialog stands over it.
		const cover = (await view?.picture()) ?? null;
		return (await visitSpaces(format, { ...build, cover })) === 'file';
	}

	function leaveSpaces(from: FromVisit) {
		visiting?.done(from);
		visiting = null;
		view?.take();
	}

	/** Leaves the spaces, view and all. */
	function endSpaces(from: FromVisit) {
		visits = visits.filter((visit) => visit !== visiting);
		leaveSpaces(from);
	}

	/** The person enters again, and what they were keeping waits for them: as a file, where this browser keeps nothing. */
	async function enterForSpaces(who: string) {
		const { keep = null, format = 0 } = visiting ?? {};
		if (keep && !(await setAside({ ...keep, format, who }))) return endSpaces('file');
		onspacesexpired?.();
	}

	function chooseAvatar() {
		frame.show(null);
		dressing = true;
		view?.release();
	}

	function closeAvatars() {
		dressing = false;
		view?.take();
	}
</script>

<svelte:window onkeydown={onKey} />

<div
	class="stage"
	style:top={visible.current && `${visible.current.top}px`}
	style:bottom={visible.current && 'auto'}
	style:height={visible.current && `${visible.current.height}px`}
>
	{#if start}
		{#key attempt}
			<EngineView
				bind:this={view}
				{recipe}
				{fieldPath}
				mode={frame.mode}
				{avatar}
				{proof}
				name={myName}
				{link}
				stand={arrival}
				{start}
				{started}
				onfailed={retry}
				effects={chosen.wanted}
				loudness={chosen.loudness}
				clear={pad ? acting.clear : null}
				covered={dressing || visiting !== null}
				hiddenMarkers={hidden}
				onevent={receive}
			/>
		{/key}
	{/if}
	{#if chosen.readout}
		<Readout {facts} held={() => view?.held()} />
	{:else if flags.fingers}
		<Readout {facts} held={() => view?.held()} fingers />
	{/if}
	{#if dialog && chosen.presets}
		<Graphics
			why={dialog.why}
			presets={chosen.presets}
			now={dialog.now}
			draft={dialog.draft}
			life={lifeOn}
			{gpu}
			running={dialog.running}
			{facts}
			held={() => view?.held()}
			ondescribe={describe}
			onanswer={answerGraphics}
			oncancel={() => (dialog = null)}
		/>
	{/if}
	{#if ended.is}
		<Gone body={t('engine.gone.body')} />
	{/if}
	{#if dressing}
		<Avatars
			view={avatarView.address}
			token={avatarView.token}
			current={worn}
			onchoose={onavatar}
			onclose={closeAvatars}
			onexpired={() => onavatarexpired?.()}
		/>
	{/if}
	{#if spacesView.token}
		{#each visits as visit (visit)}
			<Spaces
				view={spacesView.address}
				token={spacesView.token}
				format={visit.format}
				keep={visit.keep}
				read={readNamed}
				began={visit.began}
				onleave={leaveSpaces}
				onover={() => (visits = visits.filter((other) => other !== visit))}
				onexpired={enterForSpaces}
			/>
		{/each}
	{/if}
	{#if link}
		<Nametags anchors={frame.anchors} {peers} {me} />
	{/if}
	<Labels {labels} />
	<Waiting {waiting} />
	<Markers {markers} at={markersAt} plugins={mounted} oncommand={(command) => view?.command(command)} />
	<Side at="left">
		{#each layersOn as plugin (plugin.name)}
			{#if plugin.Layer}
				<plugin.Layer {...frame.layerOf(plugin.name)} />
			{/if}
		{/each}
	</Side>
	{#if buttons}
		<Buttons touch={touch.current}>
			{#each mounted as plugin (plugin.name)}
				{#if plugin.Button}
					<plugin.Button {...frame.layerOf(plugin.name)} />
				{/if}
			{/each}
			{#if frame.stats?.calls}
				<IconButton
					icon="wind"
					label={pet?.name ? t('engine.whistle', { name: pet.name }) : t('engine.whistleUnnamed')}
					onclick={() => view?.command({ type: 'sound', voice: 'whistle' })}
				/>
			{/if}
		</Buttons>
	{/if}
	{#if children}
		<Panel {title}>
			{@render children()}
		</Panel>
	{/if}
	<ActingDrawn {acting} plugins={mounted} touch={touch.current} onkey={(code, down) => view?.key(code, down)} />
	{#if touch.current && !pad && !frame.open}
		<Touch flying={frame.mode === 'fly' || (frame.mode.startsWith('ride.') && (frame.stats?.flying ?? false))} onkey={(code, down) => view?.key(code, down)} />
	{/if}
	<Help
		plugins={mounted}
		touch={touch.current}
		open={frame.opened === 'help'}
		onopen={() => frame.show('help')}
		onclose={() => frame.show(null)}
	/>
	{#if naming && pet}
		<Panel title={t('engine.pet.title')} corner="middle">
			{#snippet aside()}
				<IconButton icon="x" label={t('engine.pet.later')} onclick={closeNaming} />
			{/snippet}
			<form class="pet" onsubmit={namePet}>
				<Input
					bind:value={petName}
					bind:element={nameField}
					onkeydown={nameKey}
					maxlength={32}
					placeholder={t('engine.pet.name')}
					aria-label={t('engine.pet.name')}
					autocomplete="off"
					spellcheck="false"
				/>
				<Button type="submit" disabled={!petName.trim()}>{t('engine.pet.give')}</Button>
			</form>
		</Panel>
	{/if}
	{#if fetching}
		<div class="fetching">
			<Spinner label={t('engine.avatar.loading')} />
			<span aria-hidden="true">{t('engine.avatar.loading')}</span>
		</div>
	{/if}
	<Top {frame} plugins={layersOn} hidden={pad} played={acting.lent}>
		{#snippet bar()}
			<WorldBar name={children ? undefined : title} at={chosen.game.place ? (frame.stats ?? null) : null} />
			{#if awaySaid}
				<div class="notice" role="status">{t('engine.away')}</div>
			{:else if role}
				<div class="notice" role="status">
					{role === 'admin' ? t('engine.role.admin') : role === 'builder' ? t('engine.role.builder') : t('engine.role.none')}
				</div>
			{:else if coming}
				<div class="notice" role="status">
					{pet?.name ? t('engine.pet.coming', { name: pet.name }) : t('engine.pet.comingUnnamed')}
				</div>
			{:else if tooFar}
				<div class="notice" role="status">
					{pet?.name ? t('engine.pet.tooFar', { name: pet.name }) : t('engine.pet.tooFarUnnamed')}
				</div>
			{/if}
		{/snippet}
		{#snippet corner()}
			{#if link}
				<IconButton
					icon="users"
					label={t('engine.here')}
					badge={session === 'online' ? String(peers.length + 1) : undefined}
					aria-expanded={frame.opened === 'here'}
					onclick={() => frame.toggle('here')}
				/>
			{/if}
			<IconButton icon="person-standing" label={t('engine.avatars')} aria-expanded={dressing} onclick={chooseAvatar} />
			<IconButton icon="settings" label={t('engine.settings')} aria-expanded={frame.opened === 'settings'} onclick={() => frame.toggle('settings')} />
			{#if touch.current}
				<IconButton icon="circle-help" label={t('engine.help')} aria-expanded={frame.opened === 'help'} onclick={() => frame.toggle('help')} />
			{/if}
		{/snippet}
	</Top>
	{#if frame.opened === 'here' && link}
		<Panel title={t('engine.here')} corner="side">
			{#snippet aside()}
				<span class="corner">
					<Badge variant={session === 'online' ? 'solid' : 'outline'}>{t(`engine.session.${session}`)}</Badge>
					<IconButton icon="x" label={t('common.close')} onclick={() => frame.show(null)} />
				</span>
			{/snippet}
			{#if onsignin}<Button variant="ghost" onclick={onsignin}>{t('door.signIn')}</Button>{/if}
			<Button variant="ghost" onclick={chooseAvatar}><Icon name="person-standing" />{t('engine.avatars')}</Button>
			<ul class="here">
				{#if session === 'online'}
					<li class="you">
						{#if editing}
							<Input
								bind:element={nameInput}
								bind:value={draft}
								maxlength={NAME_CHARS * 2}
								placeholder={t('engine.here.name')}
								aria-label={t('engine.here.name')}
								autocomplete="off"
								spellcheck="false"
								onkeydown={onNameKey}
								onblur={keepName}
							/>
						{:else}
							<span>{myName || t('engine.here.you')}</span>
							{#if myName}<span class="muted">{t('engine.here.you')}</span>{/if}
							{#if !account}
								<button type="button" class="edit" title={t('engine.here.rename')} onclick={editName}>
									<Icon name="pencil" label={t('engine.here.rename')} />
								</button>
							{/if}
						{/if}
					</li>
				{/if}
				{#each peers as peer (peer.session)}
					<li>{who(peer)}</li>
				{/each}
			</ul>
		</Panel>
	{:else if frame.opened === 'settings'}
		<Settings
			{effects}
			presets={chosen.presets}
			base={chosen.base}
			custom={chosen.custom}
			onpicture={(picture) => chosen.pick(picture)}
			onchange={(next) => chosen.choose(next)}
			onmachine={() => openGraphics(null)}
			fps={frame.stats?.fps}
			loudness={chosen.loudness ?? loudnessDefaults}
			onloudness={(next) => chosen.chooseLoudness(next)}
			game={{ ...chosen.game, readout: chosen.readout }}
			ongame={(next) => chosen.chooseGame(next)}
			life={lifeOn}
			plugins={onswitch && link
				? {
						list: switched,
						on: isOn,
						props: (name) => frame.layerOf(name),
						busy: session !== 'online' || switching !== null,
						onturn: turn
					}
				: undefined}
			day={level === 'admin' && link && day
				? {
						minutes: day.minutes,
						lengths: day.lengths,
						busy: session !== 'online' || choosing,
						refused: day.refused,
						onchoose: chooseDay
					}
				: undefined}
			onclose={() => frame.show(null)}
		/>
	{/if}
</div>

<style>
	/* Nothing over the world is text to select: a finger that drags the
	   world and then taps a button would otherwise paint the whole page
	   selected. What is typed into stays selectable. */
	.stage {
		position: fixed;
		inset: 0;
		overflow: hidden;
		user-select: none;
		-webkit-user-select: none;
		-webkit-touch-callout: none;
	}
	.stage :global(:is(input, textarea)) {
		user-select: text;
		-webkit-user-select: text;
	}
	.pet {
		display: flex;
		gap: var(--sp-2);
	}
	/* What the person is told in passing, under the bar: that the world does
	   not answer, that their role changed, or why a whistle called nothing. */
	.notice {
		padding: var(--sp-2) var(--sp-3);
		background: var(--bg-overlay);
		color: var(--text);
		pointer-events: none;
	}
	/* The wait for an avatar on its way, at the bottom middle, in the voice
	   of the engine's own waits. It shows after a beat, so a file that lands
	   at once never flashes it. */
	.fetching {
		position: absolute;
		bottom: var(--sp-5);
		left: 50%;
		z-index: var(--z-panel);
		display: flex;
		align-items: center;
		gap: var(--sp-2);
		min-height: var(--control-h);
		padding: 0 var(--sp-3);
		background: var(--bg-overlay);
		color: var(--text-muted);
		letter-spacing: var(--ls-caps);
		text-transform: uppercase;
		pointer-events: none;
		transform: translateX(-50%);
		animation: appear 200ms ease 300ms both;
	}
	@keyframes appear {
		from {
			opacity: 0;
		}
		to {
			opacity: 1;
		}
	}
	.corner {
		display: flex;
		align-items: center;
		gap: var(--sp-2);
	}
	.here {
		display: flex;
		flex-direction: column;
		gap: var(--sp-1);
	}
	.you {
		display: flex;
		align-items: center;
		gap: var(--sp-2);
		min-height: var(--control-h);
	}
	.muted {
		color: var(--text-muted);
	}
	.edit {
		display: inline-grid;
		place-items: center;
		width: var(--control-h);
		height: var(--control-h);
		border: none;
		background: none;
		color: var(--text-muted);
		cursor: pointer;
	}
	.edit:hover {
		color: var(--text);
	}
</style>

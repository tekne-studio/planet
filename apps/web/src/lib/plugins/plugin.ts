/**
 * A plugin's half in the web front end, and what the stage offers it: a layer
 * over the world, the core's readings as props, and the seam under the
 * plugin's own name.
 */
import type { Component } from 'svelte';
import type { Source } from '$lib/arriving';
import type { IconName } from '$lib/ds';
import type { Anchor, CabinetTemplate, CartridgeCover, Command, Mode, PeerInfo } from '$lib/engine';
import type { Place } from '$lib/space';
import type { Author } from '$lib/visit';

/** The seam, as one plugin reaches it. */
export interface Seam {
	/** Sends a command of this plugin: `say` goes out as `chat.say`. */
	command(kind: string, body?: Record<string, unknown>): void;
	/** Sends one of the core's own commands: go to a place, take a mode. */
	core(command: Command): void;
	/**
	 * Hears this plugin's events, each under its name without the plugin's:
	 * `said` for `chat.said`. Returns how to stop hearing.
	 */
	listen(hear: (kind: string, event: Record<string, unknown>) => void): () => void;
	/** Lets the world go, so a form in the layer has the keys and the pointer. */
	release(): void;
	/** Hands the world back. */
	take(): void;
	/** Opens a panel of this plugin's in the page's one place for them, by the name a tool of it gives, or closes what is open. */
	show(panel: string | null): void;
	/**
	 * Sends a file to the world under the page's key, and resolves to the
	 * asset's name, `asset://<sha256>.<ext>` (`$lib/files`). Throws a
	 * `Refused` with the world's code: `kind`, `size`, `level`, `key`.
	 */
	upload(file: Blob): Promise<string>;
	/**
	 * The bytes of a file the world holds, by its name,
	 * `asset://<sha256>.<ext>`. Throws a `Refused`, `unreachable`, when the
	 * world does not give it.
	 */
	read(asset: string): Promise<Blob>;
	/**
	 * Has the world take a file from its host by the pass a `Source` came
	 * with, and resolves to whether it did: false asks for its bytes. Throws
	 * a `Refused` as `upload` does.
	 */
	bring(asset: string, pass: string): Promise<boolean>;
	/** What a file the world holds weighs, by its name, with none of it read where the world says. Throws a `Refused`, `unreachable`. */
	length(asset: string): Promise<number>;
	/** Whether the world already holds a file, by its name. Throws a `Refused`, `unreachable`, when the world does not say. */
	holds(asset: string): Promise<boolean>;
	/**
	 * Weighs a file the world judges by what it holds, before it is sent:
	 * a 3D model (`.glb`) against what a world draws of one, a cartridge
	 * (`.wasm`) against the contract. Throws a `Refused` with why: for a
	 * model `broken`, `triangles`, `texels`, `materials` or `vertices`; for
	 * a cartridge the code the world refuses it with, the emulator's
	 * `check`, which the world judges by too.
	 */
	weigh(file: Blob): Promise<void>;
	/** The layout a cabinet's skin is painted on, as the engine lays a skin. Null with no engine built. */
	cabinetTemplate(): Promise<CabinetTemplate | null>;
	/**
	 * The cover of a cartridge the world holds, `asset://<sha256>.wasm`,
	 * read from its file: a game this version ships or one someone sent.
	 * Null with no engine built or a file that cannot be read.
	 */
	cover(cart: string): Promise<CartridgeCover | null>;
	/**
	 * Opens the page the world names for it, for the person to choose a
	 * space of their own, and resolves to its build, which may still be on
	 * its way: null when they leave with none. `format` is the latest a build read here may have, so one
	 * later than it is shown as such and not chosen. Only where the reading
	 * `spaces` says so.
	 */
	space(format: number): Promise<Brought | null>;
	/**
	 * Keeps a build of this world's as a new space of the person's, in the
	 * same page, which says how it went. True when they would have a file in
	 * its place. Only where the reading `spaces` says so.
	 */
	keep(build: Headed, format: number): Promise<boolean>;
}

/** A build of this world's by its head, which says all of it but the files it shows: those stay in the world, by their names, in the order they follow it. */
export interface Headed {
	head: Blob;
	files: readonly string[];
}

/** A build to keep as a space, and a picture of it. */
export interface Keeping extends Headed {
	cover: Blob | null;
}

/** A space of the person's, brought to be placed here. */
export interface Brought {
	/** Empty for one its owner has not named. */
	name: string;
	/** Its build, read as it comes. */
	file: Source;
}

/** The seam of a plugin's view of a file alone: no world to ask, so what it reads is the files the page keeps. */
export type AloneSeam = Pick<Seam, 'command' | 'listen' | 'read'>;

/** What a space was before a session changed it: when it was that, and a picture of it, null for none. */
export interface SpaceBefore {
	id: string;
	saved: string;
	picture(): Promise<Blob | null>;
}

/** A space as a view of it knows it. Each throws a `Refused` with mundos's code. */
export interface AloneSpace {
	/** Empty until its owner names it. */
	readonly name: string;
	/** Where its owner's spaces are listed. */
	list: string;
	/** The light it is seen in now, which a save keeps with it. */
	readonly light: 'day' | 'night';
	/** Names it, and answers the name as it is kept. A first name past the account's limit is asked about as a save is. */
	rename(name: string): Promise<string>;
	/**
	 * Saves it: the head of its file, and each file it shows by its name. Past
	 * the account's limit one a person `asked` for has the page ask what leaves
	 * for it, and throws `file` when they would have a file, `back` when they
	 * go on building; one that goes by itself throws `full`. `sending` hears
	 * how many bytes are left to send.
	 */
	save(saving: { head: Blob; files: ReadonlyMap<string, Blob> }, asked: boolean, sending: (left: number) => void): Promise<void>;
	/** Whether what is not saved yet goes out with a page being closed: no file is owed, and the rest is small. */
	readonly parting: boolean;
	/** Asks for what lets this page go on once it was open too long, from a click: whether it came. */
	renew(): Promise<boolean>;
	/** What another tab or device saved since, null for nothing: its build, and `take` to go on from it. */
	elsewhere(): Promise<{ file: Blob; take(): void } | null>;
	/** Goes on from here over what was saved elsewhere, which stays set aside. */
	overtake(): Promise<void>;
	/** What comes next takes the place of all that was here: what is kept is set aside first. */
	anew(): void;
	/** What it was before its last sessions, the last first. */
	before(): Promise<readonly SpaceBefore[]>;
	/** Makes it that again, and answers its build; what it is now is set aside. */
	back(id: string): Promise<Blob | null>;
	/** Who sees it, as it was last saved. */
	readonly place: Place;
	/** The link a visitor opens it by. */
	readonly link: string;
	/** Publishes it as it was last saved, with a picture of it as it is now. */
	publish(): Promise<void>;
	/** Makes it private, at once. */
	unpublish(): Promise<void>;
	/** Its build stands here: one with no picture yet is given one, as soon as all of it is seen. */
	stands(): void;
}

/** What a plugin's view of a file alone is mounted with (`routes/alone`): the engine runs with no world, and the plugin is on. */
export interface AloneProps {
	seam: AloneSeam;
	/** Hands the page a file by its name, `<sha256>.<kind>`, to keep, and for the engine to show. */
	give(name: string, file: Blob): void;
	/** Whether the person walks it with a body of their own; else an eye turns about it. */
	walks: boolean;
	/** Goes in with one's own body, or back out. */
	walk(on: boolean): void;
	/** Whether the screen is touched, where there are no keys and no block is placed by hand. */
	touch: boolean;
	/** The file the page was opened with, null when a person is to choose one. */
	file: Blob | null;
	/** The space it is, kept by its owner: the file is its own, and what changes is saved there. Null for a file seen alone. */
	space: AloneSpace | null;
}

/** What a plugin's view of another person's build is mounted with (`routes/alone`): the engine takes no change of it, and copies nothing. */
export interface VisitProps extends Pick<AloneProps, 'seam' | 'give'> {
	/** The build, whole. */
	file: Blob;
	visit: {
		readonly name: string;
		readonly author: Author;
		/** Where the published spaces are listed. */
		readonly list: string;
		/** Whether it stopped being published since it was opened. */
		gone(): Promise<boolean>;
	};
}

/** What a plugin's layer is mounted with, while its plugin is on in this world. */
export interface LayerProps {
	seam: Seam;
	/** Whether the link to the world is open. */
	online: boolean;
	/** Whether that link was open and dropped: the page is opening it again, and the layer stays meanwhile. */
	dropped: boolean;
	/** Whether a file is seen alone, with no world round it (`routes/alone`): nobody else is there, and the page keeps the files. */
	alone: boolean;
	/** Whether what is seen alone is another person's, to be looked at and never changed. */
	visits: boolean;
	/** This client's own session, while online. */
	me: number | null;
	/**
	 * Whether this session builds here: the world said its level builds, and
	 * the screen is no touch screen, which walks a world and builds nothing in it.
	 */
	builds: boolean;
	/** Whether this person may bring a space of their own here (`Seam.space`). */
	spaces: boolean;
	/** A touch screen: fingers and no keys, a small screen held in the hand. */
	touch: boolean;
	/** This plugin's panel that is open (`Seam.show`), by its name; null while none is. */
	panel: string | null;
	/** The paints a cell can take, as `#rrggbb`, in order: the world's palette. */
	palette: string[];
	peers: PeerInfo[];
	/** Where every head in view is on the screen, each frame. */
	anchors: Anchor[];
	/** How the body moves: on foot, in flight, or in a way a plugin gives, `ride.board`. */
	mode: Mode;
	/** Whether the body's controls are lent to a plugin: the keys are its, Enter and Escape among them. */
	lent: boolean;
	/** How fast the body goes, metres a second, as the engine last said; null before it says. */
	speed_mps: number | null;
	/** How high the feet are over the ground or the sea under them, metres, as the engine last said; null before it says. */
	altitude_m: number | null;
	/** The pace the body goes at in a way that goes in paces, by the name its plugin gave it; null otherwise. */
	pace: string | null;
}

/** The core's readings a layer is mounted with: every prop but the seam. */
export type Readings = Omit<LayerProps, 'seam'>;

/** Where the page reads each reading from, one function a reading. */
export type Reads = { readonly [Key in keyof Readings]: () => Readings[Key] };

/**
 * A plugin's props, built once for as long as it is mounted: the seam a
 * value, which never changes, and each reading a getter of its own. Svelte
 * tracks what a getter reads, so an effect that reads the seam reruns never,
 * and one that reads `mode` reruns when the mode changes, not each frame the
 * speed does. A props object built anew for each change would rerun every
 * effect of every layer on any reading's change.
 */
export function layerProps(seam: Seam, reads: Reads): LayerProps {
	const props = { seam } as LayerProps;
	for (const key of Object.keys(reads) as (keyof Readings)[]) {
		Object.defineProperty(props, key, { get: reads[key], enumerable: true });
	}
	return props;
}

/** A key of a plugin, as the help panel lists it while the plugin is on. */
export interface Hint {
	/** What is pressed: said as it is, `B`, or in the plugin's words where words name it. */
	keys: string | (() => string);
	/** What it does, in the plugin's words. */
	does: () => string;
}

/**
 * A button of a plugin's in the top left corner, which opens its panel. The
 * page draws it, keeps it pressed while that panel is open, and keeps one
 * panel open at a time.
 */
export interface Tool {
	icon: IconName;
	label: () => string;
	/** The key that does the same. */
	key?: string;
	/** Whether this person is offered it here. */
	offered: (readings: Readings) => boolean;
	/** The panel it opens, by its name (`LayerProps.panel`). Without one the button is the plugin's hand: it sends the plugin's `toggle`, and is pressed while the plugin has the pointer. */
	panel?: string;
}

/** A plugin as the web front end holds it. Its words are its own (`words` in `$lib/i18n`). */
export interface WebPlugin {
	/** The name the world's statement says. The engine says which are on, at the version it speaks. */
	name: string;
	/** What it is called where an admin switches it. */
	label: () => string;
	/** What it draws over the world. A plugin with nothing to show has none. */
	Layer?: Component<LayerProps>;
	/** Its buttons in the top left corner, in order. */
	tools?: readonly Tool[];
	/** Whether that layer changes what stands: the page at `/alone` draws it too, over the file seen there. */
	alters?: boolean;
	/**
	 * Its button over the world, one control: the page lays every plugin's
	 * in one group at the bottom right, beside the thumbs on a touch screen,
	 * and hides the group while the controls are lent.
	 */
	Button?: Component<LayerProps>;
	/**
	 * Its settings, the world's: mounted in Settings > Plugins under its
	 * switch while it is on, for one who may switch plugins. It asks and
	 * hears through its seam, and shows what the world says is in force.
	 */
	Settings?: Component<LayerProps>;
	/**
	 * Its view of a file alone, with no world round it: what the page at
	 * `/alone` shows, beside the layers that change it. Loaded by that page only.
	 */
	alone?: () => Promise<Component<AloneProps>>;
	/** Its view of a build another person published, to look at. */
	visit?: () => Promise<Component<VisitProps>>;
	/** The keys it asks for, for the help panel. */
	hints?: readonly Hint[];
	/** Reads a key of its own words: the thing and the verbs of what it offers to the prompt. */
	words?: (key: string) => string;
}

/** A line of what a world's admin switches: a plugin, or a system of the core switched as one, with no settings of its own. */
export type Switched = Pick<WebPlugin, 'name' | 'label' | 'Settings'>;

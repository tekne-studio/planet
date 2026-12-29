import { layerProps, type LayerProps, type Reads, type Seam, type Tool } from '$lib/plugins/plugin';
import { touch } from '$lib/touch.svelte';
import { Acting } from './acts.svelte';
import { isPluginEvent, loadEngine, type Anchor, type Command, type EngineEvent, type Mode, type PluginCommand, type PluginEvent } from './index';
import { weigh } from './judge';

/** The engine as a page's frame reaches it, once it runs: before that, what is asked is dropped. */
export interface Hands {
	command(command: Command | PluginCommand): void;
	/** Lets what is seen go, so a form has the keys and the pointer. */
	release(): void;
	/** Hands it back. */
	take(): void;
}

/** What a page answers a plugin's seam with: the files, and the person's spaces. */
export type Holdings = Pick<Seam, 'upload' | 'bring' | 'read' | 'length' | 'holds' | 'cover' | 'space' | 'keep'>;

/** The readings that are the page's own to say; the rest the frame reads off the engine. */
export type PageReads = Omit<Reads, 'touch' | 'palette' | 'anchors' | 'mode' | 'lent' | 'panel' | 'speed_mps' | 'altitude_m' | 'pace'>;

/**
 * What stands round an engine, whether round it there is a world or a build
 * alone: what the engine last said of the body, the seam and the readings each
 * plugin's half is mounted with, and which panel is open. The page hands it
 * every event.
 *
 * One thing is open at a time: a panel of the page, or the hand of one plugin,
 * which the engine keeps. A panel opening puts the hand down, and a plugin
 * taking the pointer or the controls closes the panel.
 */
export class Frame {
	/** What the prompt offers, and the controls while they are lent. */
	readonly acting = new Acting();
	mode = $state<Mode>('walk');
	stats = $state<Extract<EngineEvent, { type: 'stats' }>>();
	anchors = $state.raw<Anchor[]>([]);
	/** The paints a cell can take: the world's palette, which a plugin's layer shows. */
	palette = $state.raw<string[]>([]);
	/** The page's panel that is open, by its name; a plugin's under the plugin's, `items.landmarks`. */
	opened = $state<string | null>(null);
	/** The plugin with the pointer: its panel is the one open. */
	hand = $state<string | null>(null);
	/** Whether a panel is open, whoever's: on a touch screen it lies over the thumbs, which wait. */
	readonly open = $derived(this.opened !== null || this.hand !== null);

	#hands: Hands;
	#holdings: Holdings;
	#reads: Omit<Reads, 'panel'>;
	#hearing = new Map<string, Set<(kind: string, event: Record<string, unknown>) => void>>();
	#layers = new Map<string, LayerProps>();

	constructor(hands: Hands, holdings: Holdings, reads: PageReads) {
		this.#hands = hands;
		this.#holdings = holdings;
		this.#reads = {
			...reads,
			touch: () => touch.current,
			palette: () => this.palette,
			anchors: () => this.anchors,
			mode: () => this.mode,
			lent: () => this.acting.lent,
			speed_mps: () => this.stats?.speed_mps ?? null,
			altitude_m: () => this.stats?.altitude_m ?? null,
			pace: () => this.stats?.pace ?? null
		};
	}

	/** Opens one panel of the page, or none. */
	show(panel: string | null) {
		if (this.opened === panel) return;
		this.opened = panel;
		if (panel) this.#hands.command({ type: 'put_down' });
	}

	toggle(panel: string) {
		this.show(this.opened === panel ? null : panel);
	}

	/** Lets what is seen go, so what lies over it has the keys and the pointer. */
	release() {
		this.#hands.release();
	}

	/** Whether what a tool opens is open. */
	pressed(plugin: string, tool: Tool): boolean {
		return tool.panel ? this.opened === `${plugin}.${tool.panel}` : this.hand === plugin;
	}

	press(plugin: string, tool: Tool) {
		if (tool.panel) this.toggle(`${plugin}.${tool.panel}`);
		else this.#hands.command({ type: `${plugin}.toggle` });
	}

	/**
	 * A key no dialog and no field took: Escape closes the panel, and O opens
	 * and closes the settings, letting what is seen go so they can be used.
	 */
	key(event: KeyboardEvent) {
		if (event.defaultPrevented) return;
		if (event.key === 'Escape' && this.opened) return this.show(null);
		if (event.code !== 'KeyO' || event.repeat || event.ctrlKey || event.metaKey || event.altKey || this.acting.lent || typing(event.target)) return;
		this.toggle('settings');
		if (this.opened === 'settings') this.#hands.release();
	}

	hear(event: EngineEvent | PluginEvent) {
		this.acting.hear(event);
		if (isPluginEvent(event)) return this.#say(event);
		if (event.type === 'pointer_changed') this.hand = event.plugin;
		if ((event.type === 'pointer_changed' || event.type === 'controls_changed') && event.plugin) this.opened = null;
		else if (event.type === 'mode_changed') this.mode = event.mode;
		else if (event.type === 'stats') this.stats = event;
		else if (event.type === 'anchors') this.anchors = event.anchors;
		else if (event.type === 'palette') this.palette = event.colors;
	}

	#say(event: PluginEvent) {
		const dot = event.type.indexOf('.');
		const kind = event.type.slice(dot + 1);
		for (const hear of [...(this.#hearing.get(event.type.slice(0, dot)) ?? [])]) hear(kind, event);
	}

	/** What a plugin's layer and button are mounted with: the same object for as long as the page is. */
	layerOf(plugin: string): LayerProps {
		let props = this.#layers.get(plugin);
		if (!props) {
			props = layerProps(this.#seamOf(plugin), { ...this.#reads, panel: () => (this.opened?.startsWith(`${plugin}.`) ? this.opened.slice(plugin.length + 1) : null) });
			this.#layers.set(plugin, props);
		}
		return props;
	}

	/** The seam under a plugin's name. */
	#seamOf(plugin: string): Seam {
		return {
			...this.#holdings,
			command: (kind, body = {}) => this.#hands.command({ ...body, type: `${plugin}.${kind}` }),
			core: (command) => this.#hands.command(command),
			listen: (hear) => {
				const heard = this.#hearing.get(plugin) ?? new Set();
				this.#hearing.set(plugin, heard.add(hear));
				return () => heard.delete(hear);
			},
			release: () => this.#hands.release(),
			take: () => this.#hands.take(),
			show: (panel) => this.show(panel && `${plugin}.${panel}`),
			weigh,
			cabinetTemplate: async () => (await loadEngine())?.cabinetTemplate() ?? null
		};
	}
}

/** Whether a key pressed there is typed, or answers a dialog. */
export function typing(target: EventTarget | null): boolean {
	return target instanceof HTMLElement && (target.isContentEditable || target.closest('input, textarea, select, dialog') !== null);
}

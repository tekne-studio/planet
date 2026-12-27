import type { Clear, EngineEvent, PluginEvent, Prompt, PromptAt, Stick } from './index';
import type { Control } from './controls';
import { pressedBy } from './reads';

/**
 * What a person can act on, as the engine last said it: what the prompt
 * offers, and the controls while they are lent to a plugin. A page with an
 * engine hands it every event and draws it by `Acting.svelte`, whether round
 * the engine there is a world or a file alone.
 */
export class Acting {
	/** What the prompt offers. */
	prompt = $state.raw<Prompt | null>(null);
	/** Where its point is on the screen, and where it hangs over it, while it is a point in view. */
	at = $state.raw<PromptAt | null>(null);
	/** How far its ring has closed, while a hold is held; and how many taps and holds acted on it, each felt on the card. */
	ring = $state<number | null>(null);
	taps = $state(0);
	holds = $state(0);
	/** The plugin the controls are lent to: the keys are its, and the bar says them. */
	holder = $state<string | null>(null);
	/** Whether it reads the pointer: a finger on the part the pad leaves clear is then the world's. */
	readsPointer = $state(false);
	/** Whether they came back unasked while the person played: the console's keys press nothing until Esc. */
	stopped = $state(false);
	/** What of the controls it reads, which the bar and the pad show. */
	holding = $state.raw<Control[]>([]);
	/** The stick a finger holds, while one does. */
	stick = $state.raw<Stick | null>(null);
	/** What a touch screen's pad leaves clear, where a game played goes, while it is in. */
	clear = $state.raw<Clear | null>(null);
	/** Whether the page is the game's: lent, or a game stopped under the person's keys. */
	lent = $derived(this.holder !== null || this.stopped);

	hear(event: EngineEvent | PluginEvent) {
		if (event.type === 'controls_changed') {
			this.holder = event.plugin;
			this.readsPointer = event.pointer;
			this.stopped = event.stopped;
			this.holding = pressedBy(event.controls);
		} else if (event.type === 'prompt') {
			this.prompt = event.prompt;
			this.at = null;
		} else if (event.type === 'prompt_at') this.at = event;
		else if (event.type === 'acted') {
			if (event.plugin !== this.prompt?.plugin || event.id !== this.prompt.id) return;
			if (event.act === 'tap') this.taps += 1;
			else this.holds += 1;
		} else if (event.type === 'ring') this.ring = event.closed;
		else if (event.type === 'stick') this.stick = event.stick;
	}
}

import { keep, kept } from '$lib/kept';
import type { Effects, Loudness, Presets } from './index';
import { filled, gameChosen, matching, presetName, readGame, readLoudness, readoutOn, type Game, type Picture, type PresetName } from './settings';
import { picked } from './start';

/**
 * What a person chose of how the picture is made, how loud it is and what
 * floats over it. It belongs to the machine, not to the account: a phone and
 * a desktop want different answers, so this browser keeps it: the effects
 * asked, the preset last picked, which gives each knob its default, and the
 * knobs as last set off the presets, which Custom returns to. Until a picture
 * is kept, what starts is the machine's default.
 */
export class Preferences {
	/** What is asked of the engine. */
	wanted = $state<Effects>();
	/** The light, the medium and the high picture, as the engine defines them. */
	presets = $state<Presets>();
	base = $state<PresetName>('high');
	custom = $state.raw<Effects | null>(null);
	/** Whether a picture the engine reads is kept, by the panel or the dialog. */
	pictureKept = $state(false);
	/** How loud each group of what is heard is. Undefined until read, so the shell hears the kept levels first. */
	loudness = $state<Loudness>();
	game = $state<Game>(readGame(null));
	/** The game is what this browser kept, and no longer what a new one starts with. */
	gameRead = $state(false);
	#readoutSaid = $state<boolean | null>(null);
	/** Whether the readout shows: as the address says for this visit, till the person turns it. */
	readonly readout = $derived(readoutOn(this.#readoutSaid, this.game));

	/** `readout` is what the address says of it. */
	constructor(readout: boolean | null = null) {
		this.#readoutSaid = readout;
	}

	/** Reads what this browser kept of the sound and the game. */
	read() {
		this.loudness = readLoudness(kept('sound'));
		this.game = readGame(kept('game'));
		this.gameRead = true;
	}

	/** What the engine starts with: what this browser kept, else the light picture or High. */
	start(presets: Presets, light: boolean) {
		this.presets = presets;
		this.custom = filled(kept('custom'), presets, null);
		const named = presetName(kept('preset'));
		const effects = filled(kept('effects'), presets, named);
		this.pictureKept = effects !== null;
		const now = picked(presets, { effects, named }, light);
		this.base = now.base;
		this.wanted = now.effects;
		// A choice kept before Custom was kept is what Custom returns to.
		if (!matching(now.effects, presets) && !this.custom) this.custom = now.effects;
		return now.effects;
	}

	/** A knob moved: the picture is Custom, and Custom is this. */
	choose(next: Effects) {
		this.wanted = next;
		this.pictureKept = true;
		keep('effects', JSON.stringify(next));
		if (this.presets && matching(next, this.presets)) return;
		this.custom = next;
		keep('custom', JSON.stringify(next));
	}

	pick(picture: Picture) {
		if (picture === 'custom') {
			if (this.custom) this.choose(this.custom);
			return;
		}
		if (!this.presets) return;
		this.base = picture;
		this.wanted = this.presets[picture];
		this.pictureKept = true;
		keep('preset', picture);
		keep('effects', JSON.stringify(this.wanted));
	}

	chooseLoudness(next: Loudness) {
		this.loudness = next;
		keep('sound', JSON.stringify(next));
	}

	chooseGame(next: Game) {
		({ game: this.game, said: this.#readoutSaid } = gameChosen(next, this.#readoutSaid, this.game));
		keep('game', JSON.stringify(this.game));
	}
}

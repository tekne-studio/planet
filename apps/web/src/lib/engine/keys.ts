// The console's keys, as the emulator the engine pins gives them
// (`emulator.json`): the one table every host of the console plays by, one
// person's, each key by the name the web gives it to its button's bit. The
// engine reads the same table (`client::Pad::keyed`); the page reads it to
// press a button from the touch pad and to name the keys on the desk.
import { buttons, keys } from '../../../../../arcade/emulator/emulator.json';

/** A button of the console's, by the name its emulator gives it. */
export type Button = keyof typeof buttons;

const TABLE: readonly (readonly [string, number])[] = Object.entries(keys);

const ARROWS: Readonly<Record<string, string>> = { ArrowUp: '↑', ArrowLeft: '←', ArrowDown: '↓', ArrowRight: '→' };

/** The keys that press `button`, in the table's order. */
function codesOf(button: Button): string[] {
	return TABLE.filter(([, bit]) => bit === buttons[button]).map(([code]) => code);
}

/** The key the page presses for `button`, as a touch screen's pad does: the first of the table's that press it. */
export function keyOf(button: Button): string {
	const [code] = codesOf(button);
	if (!code) throw new Error(`no key of the console's presses ${button}`);
	return code;
}

/** A key as a person reads it: `KeyV` as V, `Digit1` as 1, an arrow as one, a numpad's as the key it doubles, either side of a key as the key. */
function said(code: string): string {
	return ARROWS[code] ?? code.replace(/^(Key|Digit|Numpad)/, '').replace(/(Left|Right)$/, '');
}

/**
 * The keys that press `pressed`, as a person reads them, a row a rank: the
 * first key of each button, then the second, in the table's order, so the
 * four ways read `WASD`, then `↑←↓→`.
 */
function keysSaid(pressed: readonly Button[]): string[] {
	const columns = pressed.map((button) => [...new Set(codesOf(button).map(said))]);
	const rows = Math.max(0, ...columns.map((column) => column.length));
	return Array.from({ length: rows }, (_, row) => columns.map((column) => column[row] ?? '').join(''));
}

/**
 * The keys a hint names for a control that presses `pressed`: the first
 * hand's, each button's first key. A stick, the ways pressed by one
 * control, names the second key of each way too, the arrows, the keys
 * anyone tries first: `WASD` or `↑←↓→`. The rest of the console's keys
 * play unsaid; its table says them.
 */
export function keysNamed(pressed: readonly Button[]): string[] {
	return keysSaid(pressed).slice(0, pressed.length > 1 ? 2 : 1);
}

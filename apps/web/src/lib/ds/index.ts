/**
 * Design system: the single import point.
 *
 *   import { Button, Field, Input } from '$lib/ds';
 *
 * Project rule: every reusable UI element lives here before a second screen
 * copies it. The living catalogue is at /ds.
 */
export { default as Alert } from './Alert.svelte';
export { default as Badge } from './Badge.svelte';
export { default as Bar } from './Bar.svelte';
export { default as Button } from './Button.svelte';
export { default as Checkbox } from './Checkbox.svelte';
export { default as CodeInput } from './CodeInput.svelte';
export { default as Dial } from './Dial.svelte';
export { default as Dialog } from './Dialog.svelte';
export { default as Field } from './Field.svelte';
export { default as Fold } from './Fold.svelte';
export { default as Icon } from './Icon.svelte';
export { default as IconButton } from './IconButton.svelte';
export type { IconName } from './Icon.svelte';
export { default as Input } from './Input.svelte';
export { default as KeyBadge } from './KeyBadge.svelte';
export { default as Knob } from './Knob.svelte';
export { default as Knobs } from './Knobs.svelte';
export { default as LangSwitch } from './LangSwitch.svelte';
export { default as Marker } from './Marker.svelte';
export { default as MarkerCard } from './MarkerCard.svelte';
export { default as Menu } from './Menu.svelte';
export { default as Page } from './Page.svelte';
export { default as PageHeader } from './PageHeader.svelte';
export type { Crumb } from './PageHeader.svelte';
export { default as Pager } from './Pager.svelte';
export { default as Pairs } from './Pairs.svelte';
export { default as Palette } from './Palette.svelte';
export { default as Panel } from './Panel.svelte';
export { default as RenameField } from './RenameField.svelte';
export { default as Ring } from './Ring.svelte';
export { default as Segmented } from './Segmented.svelte';
export { default as Select } from './Select.svelte';
export { default as Side } from './Side.svelte';
export { default as Slider } from './Slider.svelte';
export { default as Spinner } from './Spinner.svelte';
export { default as Stack } from './Stack.svelte';
export { default as Stat } from './Stat.svelte';
export { default as Stepper } from './Stepper.svelte';
export { default as Table } from './Table.svelte';
export { default as Tabs, panelId } from './Tabs.svelte';
export { default as ThemeToggle } from './ThemeToggle.svelte';
export { default as VectorInput } from './VectorInput.svelte';
export { default as WorldBadge } from './WorldBadge.svelte';
export { default as WorldCard } from './WorldCard.svelte';
export { default as Veil } from './Veil.svelte';
export { default as Toast } from './Toast.svelte';
export { default as Topbar } from './Topbar.svelte';
export { theme } from './theme.svelte';
export type { Theme } from './theme';

<script lang="ts">
	import { Checkbox, IconButton, Panel, Segmented } from '$lib/ds';
	import { t } from '$lib/i18n';
	import type { Light } from './index';

	// The light a build alone is seen in, from the sun in the tools: by day
	// or by night, and its shadows. It changes nothing
	// built; a space is saved with it, and opens in it.
	interface Props {
		light: Light;
		onlight: (light: Light) => void;
		shadows: boolean;
		onshadows: (on: boolean) => void;
		onclose: () => void;
	}

	let { light, onlight, shadows, onshadows, onclose }: Props = $props();

	const lights = [
		{ value: 'day', label: t('alone.light.day') },
		{ value: 'night', label: t('alone.light.night') }
	] as const;
</script>

<Panel title={t('alone.light')} corner="side">
	{#snippet aside()}
		<IconButton icon="x" label="{t('common.close')} · Esc" onclick={onclose} />
	{/snippet}
	<Segmented options={[...lights]} value={light} label={t('alone.light')} onselect={(value) => onlight(value as Light)} />
	<Checkbox checked={shadows} onchange={onshadows}>{t('engine.settings.shadows')}</Checkbox>
</Panel>

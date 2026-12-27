import type { WebPlugin } from '$lib/plugins/plugin';
import Layer from './Layer.svelte';
import { t } from './words';

/** Building in the web front end: a button in the corner, and the panel of the tool in hand. */
const build: WebPlugin = {
	name: 'build',
	label: () => t('name'),
	Layer,
	alters: true,
	alone: async () => (await import('./Alone.svelte')).default,
	hints: [
		{ keys: 'B', does: () => t('hint.build') },
		{ keys: '1 2 3 4 5', does: () => t('hint.tools') },
		{ keys: () => t('hint.look.keys'), does: () => t('hint.look') },
		{ keys: () => t('hint.turn.keys'), does: () => t('hint.turn') },
		{ keys: 'Esc', does: () => t('hint.cancel') }
	]
};

export default build;

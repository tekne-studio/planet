import type { WebPlugin } from '$lib/plugins/plugin';
import Layer from './Layer.svelte';
import { t } from './words';

/** Building in the web front end: a tool in the corner, and the panel of what is in hand. On a touch screen, over what is seen alone, the volume tool alone. */
const build: WebPlugin = {
	name: 'build',
	label: () => t('name'),
	Layer,
	tools: [{ icon: 'hammer', label: () => t('title'), key: 'B', offered: ({ builds, alone, visits, touch }) => builds || (alone && touch && !visits) }],
	alters: true,
	alone: async () => (await import('./Alone.svelte')).default,
	visit: async () => (await import('./Visit.svelte')).default,
	hints: [
		{ keys: 'B', does: () => t('hint.build') },
		{ keys: '1 2 3 4 5 6', does: () => t('hint.tools') },
		{ keys: () => t('hint.look.keys'), does: () => t('hint.look') },
		{ keys: () => t('hint.turn.keys'), does: () => t('hint.turn') },
		{ keys: 'Esc', does: () => t('hint.cancel') }
	]
};

export default build;

import type { WebPlugin } from '$lib/plugins/plugin';
import Layer from './Layer.svelte';
import Settings from './Settings.svelte';
import { said, t } from './words';

/** Items in the web front end: the menu in the top left corner of things to place, and its one setting, the world's. */
const items: WebPlugin = {
	name: 'items',
	label: () => t('name'),
	Layer,
	alters: true,
	Settings,
	words: said,
	hints: [
		{ keys: 'I', does: () => t('hint.items') },
		{ keys: () => t('hint.place.keys'), does: () => t('hint.place') },
		{ keys: () => t('hint.handles.keys'), does: () => t('hint.handles') },
		{ keys: () => t('hint.duplicate.keys'), does: () => t('hint.duplicate') },
		{ keys: () => t('hint.remove.keys'), does: () => t('hint.remove') }
	]
};

export default items;

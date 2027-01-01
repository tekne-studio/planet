<script lang="ts">
	import { Alert, Button, Checkbox, Icon, IconButton, Input, Palette, Panel, RenameField, Segmented, Slider, Spinner, VectorInput, type IconName } from '$lib/ds';
	import { t as core } from '$lib/i18n';
	import type { Seam } from '$lib/plugins/plugin';
	import { budget } from './budget';
	import { search } from './chart';
	import { kinds } from './kinds';
	import { edges, finishes, modes, type Edge, type Finish, type Item, type LandmarkOne, type Mode, type NearOne, type Picked, type Refusal, type Someone } from './protocol';
	import { t } from './words';

	// The panel of items. For a builder: the kinds to place, the one in hand pressed;
	// under them the controls of that kind, when it has any. Then the item
	// picked in the world, when one is: what its handles do, where it
	// stands, how it is turned, how big it is, whether it is solid, and the
	// ways to duplicate and to remove it. Then the material, the palette as building shows
	// it, which paints what is placed next and the item picked alike. The
	// foot says what to do until an item is picked. For anyone, in its place: the chart, the landmarks of the
	// world, a line a place to travel to, under a search by name. The home
	// heads it under a house, then the favourites, then the rest; a line's
	// star and house choose them.
	interface Props {
		/** Whether a build is seen alone, with no world round it: there is nowhere to be led to, so no chart, and no kind that leads. */
		alone: boolean;
		/** Whether the menu is open: the pointer picks items in the world. */
		editing: boolean;
		/** The item in hand, null when none. */
		item: Item | null;
		mode: Mode;
		picked: Picked | null;
		/** The part picked as it stood when it was picked: what reset goes back to. */
		origin: Picked | null;
		/** Index into `palette`. */
		paint: number;
		finish: Finish;
		edge: Edge;
		/** The paints a part can take, as `#rrggbb`, in order. */
		palette: string[];
		/** Why the last thing asked for was not done, until the next one. */
		refused: Refusal | null;
		seam: Seam;
		/** Whether the list of what is near is open, and what it says. */
		listing: boolean;
		near: NearOne[];
		/** Whether the chart, the landmarks of the world, is open, what it says, and what its search holds. */
		charting: boolean;
		landmarks: LandmarkOne[];
		typed: string;
		onlist: (on: boolean) => void;
		/** Travel to a place code. */
		ongo: (place: string) => void;
		onsearch: (typed: string) => void;
		/** The search has the keys: the world lets them go. */
		onrelease: () => void;
		onfavour: (id: number, on: boolean) => void;
		/** Make a landmark the home, or none. */
		onhome: (id: number | null) => void;
		/** Place the item in hand in front of the body, with no click. */
		onadd: () => void;
		onclose: () => void;
		onpick: (id: number) => void;
		ontake: (item: Item | null) => void;
		onmode: (mode: Mode) => void;
		onset: (set: Partial<Omit<Picked, 'id'>>) => void;
		onduplicate: () => void;
		onremove: () => void;
		onpaint: (paint: number) => void;
		onfinish: (finish: Finish) => void;
		onedge: (edge: Edge) => void;
	}

	let {
		alone,
		editing,
		item,
		mode,
		picked,
		origin,
		paint,
		finish,
		edge,
		palette,
		refused,
		seam,
		listing,
		near,
		charting,
		landmarks,
		typed,
		onlist,
		ongo,
		onsearch,
		onrelease,
		onfavour,
		onhome,
		onadd,
		onclose,
		onpick,
		ontake,
		onmode,
		onset,
		onduplicate,
		onremove,
		onpaint,
		onfinish,
		onedge
	}: Props = $props();

	const modeIcons = { move: 'move-3d', rotate: 'rotate-3d', scale: 'scale-3d' } as const;
	const modeOptions = $derived(modes.map((value) => ({ value, label: t(`mode.${value}`) })));
	const finishOptions = $derived(finishes.map((value) => ({ value, label: t(`finish.${value}`) })));
	const edgeOptions = $derived(edges.map((value) => ({ value, label: t(`edge.${value}`) })));
	const offered = $derived(alone ? kinds.filter((kind) => !kind.leads) : kinds);
	const inHand = $derived(kinds.find((kind) => kind.name === item));
	/** How far the list reaches, metres: a plot's width, as the plugin lists it. */
	const LIST_M = 32;
	const iconOf = (of: Item): IconName => kinds.find((kind) => kind.name === of)?.icon ?? 'box';

	/** The picked item's name is edited in place: a click on it or on the pencil opens the field, and a spinner stands beside it until the plugin says the name back. */
	let renaming = $state(false);
	let savingName = $state<string | null>(null);
	$effect(() => {
		if (savingName !== null && (picked?.name ?? '') === savingName) savingName = null;
		if (!picked) {
			renaming = false;
			savingName = null;
		}
	});
	function rename(name: string) {
		savingName = name.trim();
		onset({ name: name.trim() });
	}
	/** A sound has a place and nothing else: no handles to choose, no turn, no size, nothing to stand on. */
	const placeOnly = $derived(picked?.item === 'sound');
	const pickedKind = $derived(picked ? kinds.find((kind) => kind.name === picked.item) : undefined);
	const vector = (values: number[]) => [values[0], values[1], values[2]] as [number, number, number];
	/** What the material section paints: the kind in hand, else the kind picked. A cube takes a finish and an edge; a landmark, a portal and a cabinet their colour alone. */
	const material = $derived(item ?? picked?.item ?? null);
	const showMaterial = $derived(material === 'cube' || material === 'landmark' || material === 'portal' || material === 'cabinet');
	/** Who placed the part picked and who set it last, as the world said: a visitor bears no name. */
	/** Someone who changed a part, as said: a visitor's name is one anyone could take, so it is said as a visitor's. */
	const byName = ({ name, visitor }: Someone) =>
		visitor ? (name ? t('by.visitor', { name }) : t('by.nobody')) : name || t('by.account');
	const found = $derived(search(landmarks, typed));
	/** How far a landmark is, said short. */
	function away(m: number | null): string {
		if (m === null) return t('landmarks.elsewhere');
		return m < 1000 ? t('near.away', { m: m.toFixed(0) }) : t('landmarks.km', { km: (m / 1000).toFixed(1) });
	}
</script>

{#if editing || charting}
	<Panel title={editing ? t('title') : t('landmarks')} corner="side">
		{#snippet aside()}
			<span class="head">
				{#if editing}
					<IconButton icon="list" label={t('near')} aria-expanded={listing} onclick={() => onlist(!listing)} />
				{/if}
				<IconButton icon="x" label="{core('common.close')} · Esc" onclick={onclose} />
			</span>
		{/snippet}
		{#if !editing}
			<section class="first">
				{#if landmarks.length === 0}
					<p class="muted">{t('landmarks.empty')}</p>
				{:else}
					<Input
						type="search"
						value={typed}
						placeholder={t('landmarks.search')}
						aria-label={t('landmarks.search')}
						autocomplete="off"
						enterkeyhint="search"
						oninput={(event) => onsearch(event.currentTarget.value)}
						onfocus={onrelease}
					/>
					{#if found.length === 0}
						<p class="muted">{t('landmarks.unfound')}</p>
					{:else}
						<ul class="near">
							{#each found as one (one.id)}
								<li class="landmark">
									<button type="button" class="one" title={t('landmarks.go', { name: one.name })} onclick={() => ongo(one.place)}>
										<Icon name={one.home ? 'house' : 'star'} />
										<span class="swatch" style:--paint={palette[one.paint % 16] ?? 'transparent'}></span>
										<span class="what">{one.name}</span>
										<span class="away">{away(one.away_m)}</span>
									</button>
									<button type="button" class="choose" aria-pressed={one.favourite} aria-label={t('landmarks.favourite')} title={t('landmarks.favourite')} onclick={() => onfavour(one.id, !one.favourite)}>
										<Icon name="star" />
									</button>
									<button type="button" class="choose" aria-pressed={one.home} aria-label={t('landmarks.home')} title={t('landmarks.home.hint')} onclick={() => onhome(one.home ? null : one.id)}>
										<Icon name="house" />
									</button>
								</li>
							{/each}
						</ul>
					{/if}
				{/if}
			</section>
		{:else}
			{#if listing}
				<section>
					<h3>{t('near')}</h3>
					{#if near.length === 0}
						<p class="muted">{t('near.empty', { m: String(LIST_M) })}</p>
					{:else}
						<ul class="near">
							{#each near as one (one.id)}
								<li>
									<button type="button" class="one" aria-pressed={picked?.id === one.id} onclick={() => onpick(one.id)}>
										<Icon name={iconOf(one.item)} />
										<span class="swatch" style:--paint={palette[one.paint % 16] ?? 'transparent'}></span>
										<span class="what">{one.name ?? kinds.find((kind) => kind.name === one.item)?.label() ?? one.item}</span>
										<span class="away">{t('near.away', { m: one.away_m.toFixed(1) })}</span>
									</button>
								</li>
							{/each}
						</ul>
					{/if}
				</section>
			{/if}
			<div class="kinds" role="group" aria-label={t('kind')}>
				{#each offered as kind (kind.name)}
					<button type="button" class="kind" aria-pressed={kind.name === item} onclick={() => ontake(kind.name === item ? null : kind.name)}>
						<Icon name={kind.icon} />
						<span>{kind.label()}</span>
					</button>
				{/each}
			</div>
			{#if inHand?.Extra || inHand?.adds}
				<section>
					{#if inHand.Extra}
						<inHand.Extra {seam} />
					{/if}
					{#if inHand.adds}
						<Button type="button" onclick={onadd}>{t('add')}</Button>
					{/if}
				</section>
			{/if}
			{#if refused}
				<Alert variant="info">{t(`refused.${refused}`, budget())}</Alert>
			{/if}
			{#if picked}
				<section>
					<header class="head">
						<h3>
							{#if pickedKind}<Icon name={pickedKind.icon} />{/if}
							{#if renaming}
								<RenameField value={picked.name ?? ''} label={t('item.name')} placeholder={pickedKind?.label() ?? t('part')} maxlength={64} onCommit={rename} onDone={() => (renaming = false)} />
							{:else}
								<button type="button" class="name" title={t('item.rename')} onclick={() => (renaming = true)}>
									{picked.name || (pickedKind ? t('picked', { kind: pickedKind.label() }) : t('part'))}
								</button>
								{#if savingName !== null}
									<Spinner label={t('item.renaming')} />
								{:else}
									<IconButton icon="pencil" label={t('item.rename')} onclick={() => (renaming = true)} />
								{/if}
							{/if}
						</h3>
						{#if !placeOnly}<Icon name={modeIcons[mode]} />{/if}
					</header>
					{#if picked.placed_by !== undefined}
						<p class="by">
							{t('by.placed', { name: byName(picked.placed_by) })}{#if picked.set_by !== undefined}<br />{t('by.set', { name: byName(picked.set_by) })}{/if}
						</p>
					{/if}
					{#if pickedKind?.Extra && !(alone && pickedKind.leads)}
						<pickedKind.Extra {seam} {picked} />
					{/if}
					{#if !placeOnly}
						<Segmented options={modeOptions} value={mode} label={t('mode')} onselect={onmode} />
					{/if}
					<VectorInput
						label={t('position')}
						axes={['u', 'v', 'h']}
						values={picked.at}
						step={0.5}
						decimals={1}
						onchange={(at) => onset({ at: vector(at) })}
						onreset={() => origin && onset({ at: origin.at })}
						resetLabel={t('reset')}
					/>
					{#if !placeOnly}
						<VectorInput
							label={t('rotation')}
							axes={['x', 'y', 'z']}
							values={picked.rotation}
							step={15}
							fine={1}
							decimals={0}
							min={-180}
							max={180}
							onchange={(rotation) => onset({ rotation: vector(rotation) })}
							onreset={() => onset({ rotation: [0, 0, 0] })}
							resetLabel={t('reset')}
						/>
						<VectorInput
							label={t('scale')}
							axes={['x', 'y', 'z']}
							values={picked.scale}
							step={0.5}
							min={0.01}
							onchange={(scale) => onset({ scale: vector(scale) })}
							onreset={() => origin && onset({ scale: origin.scale })}
							resetLabel={t('reset')}
							lockLabel={t('lock')}
							locked
						/>
						<Checkbox checked={picked.solid} onchange={(solid) => onset({ solid })}>{t('solid')}</Checkbox>
						{#if picked.solid && picked.by_shape !== undefined}
							<Checkbox checked={picked.by_shape && !picked.shapeless} disabled={picked.shapeless} onchange={(by_shape) => onset({ by_shape })}>{t('solid.shape')}</Checkbox>
							{#if picked.shapeless}
								<Alert variant="info">{t('solid.shapeless')}</Alert>
							{/if}
						{/if}
					{/if}
					{#if picked.item === 'picture' || picked.item === 'video' || picked.lamp || picked.emits}
						<Slider label={t('shine')} value={picked.shine} min={0} max={8} step={0.1} format={(n) => n.toFixed(1)} oninput={(shine) => onset({ shine })} />
					{/if}
					{#if picked.sound}
						<Checkbox checked={!picked.muted} onchange={(on) => onset({ muted: !on })}>{t('sound.on')}</Checkbox>
					{/if}
					{#if picked.sound && !picked.muted}
						<Slider label={t('volume')} value={picked.volume} min={0.05} max={1} step={0.05} format={(n) => `${Math.round(n * 100)}%`} oninput={(volume) => onset({ volume })} />
					{/if}
					{#if picked.lamp || (picked.sound && !picked.muted)}
						<Slider
							label={picked.sound ? t('reach.sound') : t('reach')}
							value={picked.reach_m}
							min={0}
							max={128}
							step={1}
							format={(n) => (n === 0 ? t('reach.bySize') : t('near.away', { m: n.toFixed(0) }))}
							oninput={(reach_m) => onset({ reach_m })}
						/>
					{/if}
					{#if picked.motion}
						{@const motion = picked.motion}
						<Checkbox checked={motion.on} onchange={(on) => onset({ motion: { ...motion, on } })}>{t('animate')}</Checkbox>
						{#if motion.on}
							<div class="motion" role="group" aria-label={t('animate')}>
								<VectorInput
									label={t('animate.turn')}
									axes={['x', 'y', 'z']}
									unit="rpm"
									values={motion.turn}
									step={1}
									decimals={1}
									min={-240}
									max={240}
									onchange={(turn) => onset({ motion: { ...motion, turn: vector(turn) } })}
									onreset={() => onset({ motion: { ...motion, turn: [0, 0, 0] } })}
									resetLabel={t('reset')}
								/>
								<VectorInput
									label={t('animate.travel')}
									axes={['x', 'y', 'z']}
									values={motion.travel}
									step={0.5}
									decimals={1}
									min={-256}
									max={256}
									onchange={(travel) => onset({ motion: { ...motion, travel: vector(travel) } })}
									onreset={() => onset({ motion: { ...motion, travel: [0, 0, 0] } })}
									resetLabel={t('reset')}
								/>
								<Slider label={t('animate.period')} value={motion.period_s} min={0.5} max={60} step={0.5} format={(n) => `${n.toFixed(1)} s`} oninput={(period_s) => onset({ motion: { ...motion, period_s } })} />
								<VectorInput
									label={t('animate.pivot')}
									axes={['x', 'y', 'z']}
									unit="%"
									values={motion.pivot.map((n) => n * 100)}
									step={5}
									fine={1}
									decimals={0}
									min={-1600}
									max={1600}
									onchange={(pivot) => onset({ motion: { ...motion, pivot: vector(pivot.map((n) => n / 100)) } })}
									onreset={() => onset({ motion: { ...motion, pivot: [0, 0, 0] } })}
									resetLabel={t('reset')}
								/>
							</div>
						{/if}
					{/if}
					{#if !picked.copies}<p class="muted">{t('refused.place')}</p>{/if}
					<div class="row">
						{#if picked.copies}
							<Button type="button" onclick={onduplicate}>{t('duplicate')} <kbd>{t('hint.duplicate.keys')}</kbd></Button>
						{/if}
						<Button variant="danger" type="button" onclick={onremove}>{t('remove')} <kbd>Del</kbd></Button>
					</div>
				</section>
			{/if}
			{#if showMaterial}
				<section>
					<h3>{t('material')}</h3>
					<Palette colors={palette} {paint} {finish} {edge} label={t('paint')} pick={(n) => t('paint.pick', { n: String(n) })} onpick={onpaint} />
					{#if material === 'cube'}
						<div class="row">
							<span>{t('finish')}</span>
							<Segmented options={finishOptions} value={finish} label={t('finish')} onselect={onfinish} />
						</div>
						<div class="row">
							<span>{t('edge')}</span>
							<Segmented options={edgeOptions} value={edge} label={t('edge')} onselect={onedge} />
						</div>
					{/if}
				</section>
			{/if}
			{#if item || !picked}<p class="foot">{t(item ? 'help.place' : 'help.pick')}</p>{/if}
		{/if}
	</Panel>
{/if}

<style>
	.name {
		font: inherit;
		color: inherit;
		background: none;
		border: 0;
		padding: 0;
		cursor: text;
		text-align: left;
	}
	.head {
		display: flex;
		gap: var(--sp-1);
	}
	.muted,
	.by {
		color: var(--text-muted);
	}
	.near {
		display: flex;
		flex-direction: column;
		gap: var(--sp-1);
	}
	/* A line of the list is the item's icon, its paint, its kind and how far
	   it is. */
	.one {
		display: grid;
		grid-template-columns: auto var(--sp-4) 1fr auto;
		align-items: center;
		gap: var(--sp-2);
		box-sizing: border-box;
		width: 100%;
		min-height: var(--control-h);
		padding: 0 var(--sp-2);
		border: var(--bw) solid transparent;
		background: transparent;
		color: var(--text);
		cursor: pointer;
		text-align: left;
	}
	.one:hover {
		border-color: var(--border-strong);
	}
	.one[aria-pressed='true'] {
		background: var(--action);
		color: var(--action-text);
	}
	.swatch {
		display: block;
		width: var(--sp-4);
		height: var(--sp-4);
		background: var(--paint);
	}
	.away {
		color: var(--text-muted);
		font-variant-numeric: tabular-nums;
	}
	.one[aria-pressed='true'] .away {
		color: var(--action-text);
	}
	/* A landmark's line: the line that travels, then its star and its house. */
	.landmark {
		display: grid;
		grid-template-columns: 1fr auto auto;
		align-items: center;
	}
	.choose {
		display: inline-grid;
		place-items: center;
		width: var(--control-h);
		height: var(--control-h);
		border: var(--bw) solid transparent;
		background: transparent;
		color: var(--text-muted);
		cursor: pointer;
	}
	.choose:hover {
		border-color: var(--border-strong);
		color: var(--text);
	}
	/* Chosen, the mark is filled. */
	.choose[aria-pressed='true'] {
		color: var(--text);
	}
	.choose[aria-pressed='true'] :global(svg) {
		fill: currentColor;
	}
	.kinds {
		display: grid;
		grid-template-columns: repeat(4, 1fr);
		gap: var(--sp-2);
	}
	/* The chart alone has no rule over it: it is the panel's first thing. */
	section.first {
		padding-top: 0;
		border-top: 0;
	}
	/* A kind is its icon over its name, square, pressed while in hand. */
	.kind {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: var(--sp-1);
		padding: var(--sp-3) var(--sp-2);
		border: var(--bw) solid var(--border-strong);
		background: transparent;
		color: var(--text);
		cursor: pointer;
	}
	.kind:hover,
	.kind[aria-pressed='true'] {
		background: var(--action);
		color: var(--action-text);
	}
	section {
		display: flex;
		flex-direction: column;
		gap: var(--sp-3);
		padding-top: var(--sp-3);
		border-top: var(--bw) solid var(--border);
	}
	.head {
		display: flex;
		justify-content: space-between;
		align-items: center;
		color: var(--text-muted);
	}
	/* What an animated item does, set in under its box. */
	.motion {
		display: flex;
		flex-direction: column;
		gap: var(--sp-3);
		padding-left: var(--sp-3);
		border-left: var(--bw) solid var(--border);
	}
	h3 {
		letter-spacing: var(--ls-caps);
		text-transform: uppercase;
		color: var(--text-muted);
	}
	.row {
		display: flex;
		flex-wrap: wrap;
		align-items: center;
		gap: var(--sp-2);
		color: var(--text-muted);
	}
	.row > span {
		min-width: 11ch;
	}
	kbd {
		margin-left: var(--sp-2);
		opacity: 0.55;
	}
	.foot {
		padding-top: var(--sp-3);
		border-top: var(--bw) solid var(--border);
		color: var(--text-muted);
	}
</style>

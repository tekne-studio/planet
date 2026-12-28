<script lang="ts">
	import { Alert, Button, Checkbox, Fold, IconButton, Palette, Panel, Segmented, Spinner } from '$lib/ds';
	import { n, t as core } from '$lib/i18n';
	import Cut from './Cut.svelte';
	import Placing from './Placing.svelte';
	import { bases, edges, finishes, platforms, reaches, stairDepths, stairSteps, stairWidths, tools, ways, type Base, type Brought, type Busy, type Copied, type Cuts, type Edge, type Finish, type Footing, type Refusal, type Stairs, type Tool } from './protocol';
	import { t } from './words';

	// Building: the panel that is open while a tool is in hand. It shows what its layer says is picked and asks
	// for another. What is always at hand sits in its head: take back, put
	// back, close. Under the tools, each with the key that takes it, comes
	// what the tool in hand works with. The platform tool: the size of the
	// platform and the bases it is laid on. The stairs tool: the way they go,
	// their measures, and the two ways they are made. The volume tool, in
	// folds, one open at a time: a copy of what stands around the body, to
	// place again; a build brought from one's own spaces or from a file; what
	// was copied kept, in a world; or, seen alone, a cut from under; and the
	// volume under the body, to open with nothing in it or to delete. A build in hand to be placed takes the panel until it stands
	// or is let go. Then the material a stroke or a platform lays: the palette
	// shows every colour in the finish and with the edge picked, as it will be
	// laid. The foot says how many cells
	// the stroke being drawn covers.
	interface Props {
		/** Whether fingers build, with the volume tool alone: there is no other to pick. */
		fingers: boolean;
		/** The tool in hand, null when not building. */
		tool: Tool | null;
		/** Index into `palette`. */
		paint: number;
		finish: Finish;
		edge: Edge;
		/** The side of the platform laid next, in cells. */
		platform: number;
		/** How the next flight of stairs is made. */
		stairs: Stairs;
		/** The paints a cell can take, as `#rrggbb`, in order. */
		palette: string[];
		/** Whether a volume stands under the body: one to delete, or none and one to open. */
		volume: boolean;
		/** Cells the stroke being drawn covers across, along and up. */
		stroke: [number, number, number] | null;
		/** Why the last thing asked for was not done, until the next one. */
		refused: Refusal | null;
		/** Whether there is a change to take back, and one to put back. */
		history: { undo: boolean; redo: boolean };
		/** How far around the body a copy takes, in cells, null while none is shown. */
		reach: number | null;
		/** What was copied last, null until something is. */
		copied: Copied | null;
		/** The cut set across what is seen alone, null while none is. */
		cuts: Cuts | null;
		/** The build in hand to be placed, null when there is none. */
		brought: Brought | null;
		/** What is under way with the copy or the build. */
		busy: Busy;
		/** Whether the world did not give a file the copy shows, or take one the build brings. */
		failed: 'unread' | 'unsent' | null;
		/** Whether the link to the world dropped: nothing is asked of it until it is back. */
		dropped: boolean;
		/** Whether what is built is seen alone already: a copy is not opened so again, and the page saves all of it. */
		alone: boolean;
		onbuild: (tool: Tool | null) => void;
		onpaint: (paint: number) => void;
		onfinish: (finish: Finish) => void;
		onedge: (edge: Edge) => void;
		onplatform: (side: number) => void;
		/** Lay a platform where the body stands, on a base. */
		onlay: (base: Base) => void;
		onstairs: (stairs: Stairs) => void;
		/** Stand the stairs shown ahead of the body, solid or open under the steps. */
		onclimb: (solid: boolean) => void;
		onreach: (reach: number) => void;
		/** Copy what stands within reach of the body, with the items in it or the blocks alone. */
		oncopy: (parts: boolean) => void;
		/** Save what was copied to a file. */
		onsave: () => void;
		/** Keep what was copied as a new space of the person's. Absent where none can be. */
		onkeep?: () => void;
		/** See what was copied alone, in a page of its own. */
		onalone: () => void;
		/** Open a build saved to a file. */
		onopenfile: (file: File) => void;
		/** Choose a space of the person's to bring. Absent where none can be. */
		onspace?: () => void;
		/** Take what was copied in hand, to place it. */
		onbring: () => void;
		/** Sets a cut this many blocks over the floor of what is seen alone, or none. */
		oncut: (height: number | null) => void;
		/** Takes away what stands under it. */
		oncutoff: () => void;
		onturn: (quarters: number) => void;
		onshift: (by: [number, number, number]) => void;
		onmeet: (footing: Footing) => void;
		onhold: (on: boolean) => void;
		onstand: () => void;
		ondrop: () => void;
		/** Open the volume of the plot the body is over, with nothing built in it. */
		onopenvolume: () => void;
		/** Show the volume that would open, while its button is pointed at. */
		onoutline: (on: boolean) => void;
		/** Delete the volume the body is in, with all built in it, and with the items in it when asked. */
		onclosevolume: (parts: boolean) => void;
		onundo: () => void;
		onredo: () => void;
	}

	let {
		fingers,
		tool,
		paint,
		finish,
		edge,
		platform,
		stairs,
		palette,
		volume,
		stroke,
		refused,
		history,
		reach,
		copied,
		cuts,
		brought,
		busy,
		failed,
		dropped,
		alone,
		onbuild,
		onpaint,
		onfinish,
		onedge,
		onplatform,
		onlay,
		onstairs,
		onclimb,
		onreach,
		oncopy,
		onsave,
		onkeep,
		onalone,
		onopenfile,
		onspace,
		onbring,
		oncut,
		oncutoff,
		onturn,
		onshift,
		onmeet,
		onhold,
		onstand,
		ondrop,
		onopenvolume,
		onoutline,
		onclosevolume,
		onundo,
		onredo
	}: Props = $props();

	// Each tool with the key that takes it, in the order the keys run.
	const toolOptions = $derived(tools.map((value, index) => ({ value, label: t(`tool.${value}`), hint: String(index + 1) })));
	const finishOptions = $derived(finishes.map((value) => ({ value, label: t(`finish.${value}`) })));
	const edgeOptions = $derived(edges.map((value) => ({ value, label: t(`edge.${value}`) })));
	const platformOptions = platforms.map((side) => ({ value: String(side), label: String(side) }));

	const wayOptions = $derived(ways.map((value) => ({ value, label: t(`stairs.way.${value}`) })));
	const numbers = (from: readonly number[]) => from.map((n) => ({ value: String(n), label: String(n) }));
	const stepOptions = $derived([{ value: '', label: t('stairs.way.auto') }, ...numbers(stairSteps)]);

	const reachOptions = reaches.map((cells) => ({ value: String(cells), label: `${cells / 2} m` }));

	// Whether the items in a volume are deleted with it.
	let itemsToo = $state(false);

	// Whether a copy takes the items with the blocks.
	let withItems = $state(true);

	// A choice changed asks for a new copy, as a new reach does: what was
	// copied before is not what the box says.
	function setItems(on: boolean) {
		withItems = on;
		if (reach !== null) onreach(reach);
	}

	let picker = $state<HTMLInputElement>();

	function chosen() {
		const file = picker?.files?.[0];
		// The same file chosen again is a change too.
		if (picker) picker.value = '';
		if (file) onopenfile(file);
	}
	/** The folds of a volume, one open at a time. */
	const FOLDS = 'build-volume';
</script>

{#snippet holds()}
	{#if copied}
		<p role="status">{t('copy.holds', { cells: n(copied.cells), parts: n(copied.parts) })}</p>
		{#if copied.cut}<Alert variant="info">{t('copy.cut')}</Alert>{/if}
		{#if copied.astray}<Alert variant="info">{t('copy.astray', { n: copied.astray })}</Alert>{/if}
	{/if}
{/snippet}

{#if tool}
	<Panel title={t('title')} corner="side">
		{#snippet aside()}
			<div class="head">
				<IconButton icon="undo-2" label="{t('undo')} · {t('hint.undo.keys')}" disabled={dropped || !history.undo} onclick={onundo} />
				<IconButton icon="redo-2" label="{t('redo')} · {t('hint.redo.keys')}" disabled={dropped || !history.redo} onclick={onredo} />
				<IconButton icon="x" label="{core('common.close')} · Esc" onclick={() => onbuild(null)} />
			</div>
		{/snippet}
		{#if dropped}<p role="status"><Spinner /> {t('dropped')}</p>{/if}
		<div class="body" inert={dropped}>
			{#if brought}
				<h3>{t('bring.title')}</h3>
				<Placing {brought} standing={busy === 'stand'} {onturn} {onshift} {onmeet} {onhold} {onstand} {ondrop} />
			{:else if !fingers}
				<div class="tools">
					<Segmented options={toolOptions} value={tool} label={t('tool')} onselect={(value) => onbuild(value)} />
				</div>
			{/if}
			{#if !brought && tool === 'platform'}
				<section>
					<h3>{t('size')}</h3>
					<Segmented options={platformOptions} value={String(platform)} label={t('size')} onselect={(value) => onplatform(Number(value))} />
					<div class="lay" role="group" aria-label={t('platform.lay')}>
						{#each bases as base (base)}
							<Button variant="ghost" type="button" onclick={() => onlay(base)}>{t(`lay.${base}`)}</Button>
						{/each}
					</div>
				</section>
			{:else if !brought && tool === 'stairs'}
				<section>
					<div class="row">
						<span>{t('stairs.way')}</span>
						<Segmented options={wayOptions} value={stairs.way} label={t('stairs.way')} onselect={(way) => onstairs({ ...stairs, way })} />
					</div>
					<div class="row">
						<span>{t('stairs.width')}</span>
						<Segmented options={numbers(stairWidths)} value={String(stairs.width)} label={t('stairs.width')} onselect={(n) => onstairs({ ...stairs, width: Number(n) })} />
					</div>
					<div class="row">
						<span>{t('stairs.steps')}</span>
						<Segmented options={stepOptions} value={String(stairs.steps ?? '')} label={t('stairs.steps')} onselect={(n) => onstairs({ ...stairs, steps: n ? Number(n) : null })} />
					</div>
					<div class="row">
						<span>{t('stairs.depth')}</span>
						<Segmented options={numbers(stairDepths)} value={String(stairs.depth)} label={t('stairs.depth')} onselect={(n) => onstairs({ ...stairs, depth: Number(n) })} />
					</div>
					<div class="pair" role="group" aria-label={t('platform.lay')}>
						<Button variant="ghost" type="button" onclick={() => onclimb(false)}>{t('stairs.open')}</Button>
						<Button variant="ghost" type="button" onclick={() => onclimb(true)}>{t('lay.solid')}</Button>
					</div>
				</section>
			{:else if !brought && tool === 'volume'}
				<section class="folds">
					<Fold title={t('volume.copy')} group={FOLDS} open>
						<span class="muted">{t('copy.around')}</span>
						<Segmented options={reachOptions} value={String(reach ?? '')} label={t('copy.around')} onselect={(value) => onreach(Number(value))} />
						<Checkbox checked={withItems} onchange={setItems}>{t('copy.items')}</Checkbox>
						<div class="pair">
							<Button variant="ghost" type="button" disabled={reach === null || busy === 'save' || busy === 'keep'} loading={busy === 'copy'} onclick={() => oncopy(withItems)}>{t('copy')}</Button>
							<Button variant="ghost" type="button" disabled={!copied || busy !== null} onclick={onbring}>{t('copy.bring')}</Button>
						</div>
						{@render holds()}
					</Fold>
					<Fold title={t('bring')} group={FOLDS}>
						{#if onspace}
							<Button variant="ghost" type="button" disabled={busy !== null && busy !== 'space'} loading={busy === 'space'} onclick={onspace}>{t('bring.space')}</Button>
						{/if}
						<Button variant="ghost" type="button" disabled={busy !== null && busy !== 'open'} loading={busy === 'open'} onclick={() => picker?.click()}>{t('bring.file')}</Button>
						<input bind:this={picker} type="file" accept=".build" hidden onchange={chosen} />
					</Fold>
					{#if alone}
						<Cut {cuts} group={FOLDS} {oncut} {oncutoff} />
					{:else}
						<Fold title={t('volume.keep')} group={FOLDS}>
							{#if copied}{@render holds()}{:else}<p class="muted">{t('copy.none')}</p>{/if}
							{#if onkeep}
								<Button variant="ghost" type="button" disabled={!copied || (busy !== null && busy !== 'keep')} loading={busy === 'keep'} onclick={onkeep}>{t('copy.keep')}</Button>
							{/if}
							<Button variant="ghost" type="button" disabled={!copied || busy === 'keep'} loading={busy === 'save'} onclick={onsave}>{t('copy.save')}</Button>
							<Button variant="ghost" type="button" disabled={!copied || busy !== null} onclick={onalone}>{t('alone.open')}</Button>
						</Fold>
					{/if}
					<Fold title={t(volume ? 'close' : 'volume.open')} group={FOLDS}>
						{#if volume}
							<Checkbox checked={itemsToo} onchange={(on) => (itemsToo = on)}>{t('close.items')}</Checkbox>
							<Button variant="danger" type="button" onclick={() => onclosevolume(itemsToo)}>{t('close')}</Button>
						{:else}
							<Button
								variant="ghost"
								type="button"
								onclick={onopenvolume}
								onpointerenter={() => onoutline(true)}
								onpointerleave={() => onoutline(false)}
								onfocus={() => onoutline(true)}
								onblur={() => onoutline(false)}
							>
								{t('open')}
							</Button>
						{/if}
					</Fold>
				</section>
			{/if}
			{#if failed}
				<Alert variant="danger">{t(failed === 'unread' ? 'copy.unread' : 'bring.unsent')}</Alert>
			{/if}
			{#if refused && refused !== brought?.refusal}
				<Alert variant="info">{t(`refused.${refused}`)}</Alert>
			{/if}
			{#if !brought && tool !== 'delete' && tool !== 'volume'}
				<section>
					<h3>{t('material')}</h3>
					<Palette colors={palette} {paint} {finish} {edge} label={t('paint')} pick={(n) => t('paint.pick', { n: String(n) })} onpick={onpaint} />
					<div class="row">
						<span>{t('finish')}</span>
						<Segmented options={finishOptions} value={finish} label={t('finish')} onselect={onfinish} />
					</div>
					<div class="row">
						<span>{t('edge')}</span>
						<Segmented options={edgeOptions} value={edge} label={t('edge')} onselect={onedge} />
					</div>
				</section>
			{/if}
			{#if stroke}
				<p class="foot count">
					{t('stroke.size', { x: stroke[0], y: stroke[1], z: stroke[2] })}
					<span>{t('stroke.cells', { n: stroke[0] * stroke[1] * stroke[2] })}</span>
				</p>
			{:else if !brought && tool !== 'volume'}
				<p class="foot">{t(tool === 'platform' ? 'help.platform' : tool === 'stairs' ? 'help.stairs' : 'help.stroke')}</p>
			{/if}
		</div>
	</Panel>
{/if}

<style>
	.head {
		display: flex;
		gap: var(--sp-1);
	}
	/* Three tools to a row, each under its key: the longest word fits the
	   panel in every language. */
	.tools :global(.segmented) {
		display: grid;
		grid-template-columns: repeat(3, 1fr);
		align-self: stretch;
	}
	.tools :global(button) {
		display: flex;
		flex-direction: column;
		align-items: center;
		gap: var(--sp-1);
		padding: var(--sp-2) 0;
	}
	.tools :global(kbd) {
		margin: 0;
	}
	.body {
		display: flex;
		flex-direction: column;
		gap: var(--sp-4);
	}
	.body[inert] {
		opacity: 0.55;
	}
	section {
		display: flex;
		flex-direction: column;
		gap: var(--sp-3);
		padding-top: var(--sp-3);
		border-top: var(--bw) solid var(--border);
	}
	.folds {
		gap: var(--sp-2);
	}
	.muted {
		color: var(--text-muted);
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
	/* The bases that confirm a platform, side by side whatever their words. */
	.lay {
		display: grid;
		grid-template-columns: repeat(3, 1fr);
		gap: var(--sp-2);
	}
	.lay :global(button) {
		padding-inline: 0;
	}
	.pair {
		display: grid;
		grid-template-columns: 1fr 1fr;
		gap: var(--sp-2);
	}
	.foot {
		padding-top: var(--sp-3);
		border-top: var(--bw) solid var(--border);
		color: var(--text-muted);
	}
	.count {
		display: flex;
		justify-content: space-between;
		color: var(--text);
	}
	.count span {
		color: var(--text-muted);
	}
</style>

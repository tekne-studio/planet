<script lang="ts">
	import type { Snippet } from 'svelte';
	import { enhance } from '$app/forms';
	import type { ActionResult } from '@sveltejs/kit';
	import Button from './Button.svelte';
	import IconButton from './IconButton.svelte';
	import { sideHere } from './Side.svelte';
	import { t } from '$lib/i18n';

	// Modal over the native <dialog>: focus trapped, Esc closes, page dims.
	// Project rule: EVERY destructive action passes through a confirming Dialog.
	// The box is a form. With `action` it posts to a SvelteKit form action
	// (children carry the fields); without, it calls `onconfirm`. A dialog
	// that walks a person through steps (sign in: the email, then the code)
	// reads each action's result with `onresult` and says whether it is done.
	// A dialog with one way forward, `oneWay`, has no cancel: Esc and a click
	// outside are its button, so it is answered however it is left. One with
	// nothing to confirm, no `confirmLabel`, brings its own answers in its
	// children: it has a close in its corner and no buttons under it, and only
	// that and Esc leave it, since a stray click would drop what was begun.
	// One that comes `unasked`, over whatever the person was doing, is
	// answered by its button alone, and opens with the focus on itself: a key
	// or a click meant for what is under it would answer it unread.
	interface Props {
		open?: boolean;
		title: string;
		/** The button that answers. Absent, the children answer. */
		confirmLabel?: string;
		/** A page wide and as tall as the view lets it, the whole screen on a phone; its content fills it. */
		large?: boolean;
		/**
		 * With `large` and `flush`: how much what is framed says it needs. The
		 * dialog stands as tall as that, up to its own height, and only as wide
		 * as a small one when it is not `wide`; it eases from one to the next.
		 */
		fit?: { height: number; wide: boolean } | null;
		/** Opened from the row of buttons across the top: under it, on its side (`Side`). */
		side?: boolean;
		/** Its content runs to the edges under the title: a page framed, with bars of its own. */
		flush?: boolean;
		/** Destructive: the confirm button takes the danger variant. */
		danger?: boolean;
		/** Form action to post to, for example `?/delete`. */
		action?: string;
		/**
		 * With `action`: reads the result instead of applying it to the page,
		 * and returns whether the dialog closes. Absent, the page updates and
		 * the dialog closes.
		 */
		onresult?: (result: ActionResult) => boolean | Promise<boolean>;
		onconfirm?: () => void | Promise<void>;
		/** One way forward: no cancel, and Esc or a click outside confirms. */
		oneWay?: boolean;
		/** Comes in the middle of something else: no cancel, and neither Esc, a click outside nor a key already going down answers it. */
		unasked?: boolean;
		children: Snippet;
	}

	let { open = $bindable(false), title, confirmLabel, danger = false, action, onresult, onconfirm, oneWay = false, unasked = false, large = false, fit = null, side = false, flush = false, children }: Props = $props();

	const { at } = sideHere();

	let el: HTMLDialogElement | undefined = $state();
	let form: HTMLFormElement | undefined = $state();

	/** Esc or a click outside: the cancel, or the one way forward. */
	function leave() {
		if (unasked) return;
		if (oneWay) form?.requestSubmit();
		else open = false;
	}
	let busy = $state(false);

	$effect(() => {
		if (!el) return;
		if (open && !el.open) {
			el.showModal();
			// One way forward opens on it, so Enter answers, never on a choice.
			if (unasked) el.focus();
			else if (oneWay) form?.querySelector<HTMLButtonElement>('button[type=submit]')?.focus();
		}
		if (!open && el.open) el.close();
	});

	async function confirm(event: SubmitEvent) {
		event.preventDefault();
		busy = true;
		try {
			await onconfirm?.();
		} finally {
			busy = false;
			open = false;
		}
	}
</script>

{#snippet content()}
	<header>
		<h2>{title}</h2>
		{#if !confirmLabel}<IconButton icon="x" label={t('common.close')} onclick={() => (open = false)} />{/if}
	</header>
	<div class="body">{@render children()}</div>
	{#if confirmLabel}
		<footer>
			{#if !oneWay && !unasked}
				<Button type="button" variant="ghost" onclick={() => (open = false)}>{t('common.cancel')}</Button>
			{/if}
			<Button type="submit" variant={danger ? 'danger' : 'primary'} loading={busy}>{confirmLabel}</Button>
		</footer>
	{/if}
{/snippet}

<dialog
	bind:this={el}
	class:large
	class:fitted={large && fit}
	class:small={large && fit && !fit.wide}
	style:--fit={fit && `${fit.height}px`}
	class:flush
	class:side
	class:left={side && at === 'left'}
	tabindex="-1"
	onclose={() => {
		// A browser closes one on a second Esc, whatever the first was answered.
		if (unasked && open) el?.showModal();
		else open = false;
	}}
	oncancel={(e) => {
		e.preventDefault();
		if (!busy) leave();
	}}
	onclick={(e) => {
		if (e.target === el && confirmLabel && !busy) leave();
	}}
>
	{#if action}
		<form
			bind:this={form}
			class="box"
			method="POST"
			{action}
			use:enhance={() => {
				busy = true;
				return async ({ result, update }) => {
					if (onresult) {
						const done = await onresult(result);
						busy = false;
						if (done) open = false;
						return;
					}
					await update();
					busy = false;
					open = false;
				};
			}}
		>
			{@render content()}
		</form>
	{:else}
		<form bind:this={form} class="box" onsubmit={confirm}>
			{@render content()}
		</form>
	{/if}
</dialog>

<style>
	dialog {
		/* the reset zeroes margins; <dialog> centres through margin: auto */
		margin: auto;
		padding: 0;
		border: none;
		background: transparent;
		color: var(--text);
		width: min(var(--page-narrow), calc(100vw - 2 * var(--sp-5)));
	}
	/* The box is what has the focus of one that comes unasked, never a control. */
	dialog:focus {
		outline: none;
	}
	dialog::backdrop {
		background: var(--backdrop);
	}
	.box {
		display: flex;
		flex-direction: column;
		gap: var(--sp-4);
		padding: var(--sp-5);
		border: var(--bw) solid var(--border-strong);
		background: var(--bg);
	}
	/* The size is the dialog's and never its content's: a frame has none, and
	   may say what it needs. */
	.large {
		--room-h: calc(100dvh - 2 * var(--sp-5));
		--w: min(var(--page-wide), calc(100vw - 2 * var(--sp-5)));
		--h: min(var(--dialog-large-h), var(--room-h));
		--edge: var(--bw);
		/* What stands around a frame: the title's row, as `flush` has it, and the box's edges. */
		--around-h: calc(var(--control-h) + 2 * var(--sp-2) + 2 * var(--edge));
		/* What is left for a frame, at the size the dialog is going to. */
		--frame-w: calc(var(--w) - 2 * var(--edge));
		--frame-h: calc(var(--h) - var(--around-h));
		width: var(--w);
		height: var(--h);
		max-height: none;
		overflow: hidden;
		transition:
			width var(--dur-size) var(--ease-out),
			height var(--dur-size) var(--ease-out);
	}
	.fitted {
		--h: min(calc(var(--fit) + var(--around-h)), var(--dialog-large-h), var(--room-h));
	}
	.small {
		--w: min(var(--page-narrow), calc(100vw - 2 * var(--sp-5)));
	}
	@media (prefers-reduced-motion: reduce) {
		.large {
			transition: none;
		}
	}
	/* Under the row, as a panel is: the row's own measures. */
	.side {
		--top: calc(2 * var(--sp-4) + var(--control-h) + 2 * var(--bw));
		margin: var(--top) var(--sp-4) auto auto;
		max-width: calc(100vw - 2 * var(--sp-4));
	}
	.side.left {
		margin: var(--top) auto auto var(--sp-4);
	}
	.side.large {
		--room-h: calc(100dvh - var(--top) - var(--sp-4));
	}
	.large .box {
		height: 100%;
	}
	.large .body {
		flex: 1;
		min-height: 0;
		overflow-y: auto;
	}
	@media (max-width: 640px) {
		.large.large:not(.small) {
			--edge: 0px;
			--w: 100vw;
			--h: 100dvh;
			margin: 0;
			max-width: none;
		}
		.large:where(:not(.small)) .box {
			padding: var(--sp-4);
			border: none;
		}
	}
	.flush .box {
		padding: 0;
		gap: 0;
	}
	.flush header {
		padding: var(--sp-2) var(--sp-2) var(--sp-2) var(--sp-4);
	}
	header {
		display: flex;
		align-items: center;
		justify-content: space-between;
		gap: var(--sp-3);
	}
	h2 {
		letter-spacing: var(--ls-caps);
		text-transform: uppercase;
	}
	.body {
		display: flex;
		flex-direction: column;
		gap: var(--sp-4);
		color: var(--text-muted);
		overflow-wrap: anywhere;
	}
	footer {
		display: flex;
		justify-content: flex-end;
		gap: var(--sp-3);
	}
</style>

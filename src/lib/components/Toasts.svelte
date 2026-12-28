<script lang="ts">
	// Notifications (docs/spec/notifications.md): what happened, what to do now, and up to two
	// buttons for it. Each has a place in the column, which opens as it comes and closes as it
	// goes (`noticeMotion`), so the others make way. News of the app itself (an update) has the
	// app's icon and its words in one row, and what it says more and its action, a link, under
	// them.
	import { CircleAlert, CircleCheck, Info, Lock, X } from '@lucide/svelte';

	import iconUrl from '#lib/assets/lectrix-icon.svg';
	import { app } from '#lib/stores/app.svelte.ts';
	import type { Toast, ToastAction } from '#lib/stores/notifications.svelte.ts';

	import { place } from './noticePlace.svelte.ts';
	import { noticeMotion } from './notices.ts';

	/** Each kind's icon: its shape says it as well as its colour. */
	const KINDS = {
		done: { icon: CircleCheck, color: 'text-success' },
		info: { icon: Info, color: 'text-accent' },
		refused: { icon: Lock, color: 'text-caution' },
		error: { icon: CircleAlert, color: 'text-danger' }
	} as const;

	let column: HTMLDivElement | undefined = $state();

	const actionsOf = (toast: Toast) => (toast.actions ?? []).filter((a) => a.offered?.() ?? true);

	/** The focus of a button that goes with its notification goes to the pages. */
	function dismiss(toast: Toast) {
		if (column?.contains(document.activeElement)) app.active?.viewer?.focus();
		app.dismissToast(toast.id);
	}

	function act(toast: Toast, action: ToastAction) {
		dismiss(toast);
		action.run();
	}

	/** Their time stands still while the pointer or the focus is on one. */
	function hold() {
		app.notifications.hold(!!column && (column.matches(':hover') || column.contains(document.activeElement)));
	}
</script>

<svelte:window onresize={place.measure} />

{#snippet dismissButton(toast: Toast)}
	<button type="button" class="icon-button notice-close" aria-label="Dismiss" onclick={() => dismiss(toast)}>
		<X size={16} aria-hidden="true" />
	</button>
{/snippet}

<!-- svelte-ignore a11y_no_static_element_interactions -->
<div
	bind:this={column}
	class="notice-column"
	style:right="{place.current.right}px"
	style:bottom="{place.current.bottom}px"
	style:width="{place.current.width}px"
	onpointerenter={hold}
	onpointerleave={hold}
	onfocusin={hold}
	onfocusout={() => setTimeout(hold)}
>
	{#each app.toasts as toast (toast.id)}
		{@const actions = actionsOf(toast)}
		<div
			class={['notice-slot', toast.news ? 'notice-slot-news' : !toast.suggestion && actions.length === 0 && 'notice-slot-short']}
			transition:noticeMotion
			onoutroend={hold}
		>
			{#if toast.news}
				<div class="notice notice-news bg-info-bg" role="status">
					<img src={iconUrl} alt="" class="notice-news-icon" draggable="false" />
					<p class="min-w-0 flex-1 truncate font-medium">{toast.message}</p>
					{@render dismissButton(toast)}
					{#if toast.suggestion}
						<p class="notice-news-detail">{toast.suggestion}</p>
					{/if}
					{#each actions as action (action.label)}
						<button type="button" class="notice-link font-medium" onclick={() => act(toast, action)}>{action.label}</button>
					{/each}
				</div>
			{:else}
				{@const kind = KINDS[toast.kind]}
				<div
					class={['notice notice-plain', toast.kind === 'error' ? 'bg-danger-bg' : 'bg-surface-raised']}
					role={toast.kind === 'error' ? 'alert' : 'status'}
					data-kind={toast.kind}
				>
					<kind.icon size={18} aria-hidden="true" class={['mt-px shrink-0', kind.color]} />
					<!-- A file name or an address without spaces breaks where the line ends. -->
					<div class="min-w-0 flex-1 wrap-anywhere">
						<p class="notice-title">{toast.message}</p>
						{#if toast.suggestion}
							<p class="notice-detail">{toast.suggestion}</p>
						{/if}
						{#if actions.length > 0}
							<div class="notice-actions">
								{#each actions as action (action.label)}
									<button type="button" class="button button-small" onclick={() => act(toast, action)}>{action.label}</button>
								{/each}
							</div>
						{/if}
					</div>
					{@render dismissButton(toast)}
				</div>
			{/if}
		</div>
	{/each}
</div>

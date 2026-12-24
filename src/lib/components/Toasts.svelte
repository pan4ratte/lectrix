<script lang="ts">
	// Notifications: plain-language errors with a suggested next step (section 8). Each has
	// a place in the column, which opens as it comes and closes as it goes (`noticeMotion`),
	// so the others make way. News of the app itself (an update) has the app's icon and
	// its words in one row, and what it says more and its action, a link, under them.
	import { CircleAlert, Info, X } from '@lucide/svelte';

	import iconUrl from '#lib/assets/lectrix-icon.svg';
	import { app, type Toast } from '#lib/stores/app.svelte.ts';

	import { noticeMotion } from './notices.ts';

	function act(toast: Toast) {
		toast.action?.run();
		app.dismissToast(toast.id);
	}
</script>

{#snippet dismissButton(toast: Toast)}
	<button type="button" class="icon-button size-6 shrink-0" aria-label="Dismiss" onclick={() => app.dismissToast(toast.id)}>
		<X size={14} aria-hidden="true" />
	</button>
{/snippet}

<div class="pointer-events-none fixed right-4 bottom-12 z-30 flex w-96 flex-col">
	{#each app.toasts as toast (toast.id)}
		<div class="notice-slot" transition:noticeMotion>
			{#if toast.news}
				<div class="notice notice-news pointer-events-auto rounded-panel border border-menu-line bg-info-bg" role="status">
					<img src={iconUrl} alt="" class="notice-news-icon" draggable="false" />
					<p class="min-w-0 flex-1 truncate font-medium">{toast.message}</p>
					{@render dismissButton(toast)}
					{#if toast.suggestion}
						<p class="notice-news-detail">{toast.suggestion}</p>
					{/if}
					{#if toast.action}
						<button type="button" class="notice-link font-medium" onclick={() => act(toast)}>{toast.action.label}</button>
					{/if}
				</div>
			{:else}
				<div
					class="notice pointer-events-auto flex gap-3 rounded-panel border border-menu-line p-3"
					class:bg-danger-bg={toast.kind === 'error'}
					class:bg-info-bg={toast.kind === 'info'}
					role={toast.kind === 'error' ? 'alert' : 'status'}
				>
					<span class="mt-0.5 shrink-0" class:text-danger={toast.kind === 'error'}>
						{#if toast.kind === 'error'}
							<CircleAlert size={16} aria-hidden="true" />
						{:else}
							<Info size={16} aria-hidden="true" />
						{/if}
					</span>
					<!-- A file name or an address without spaces breaks where the line ends. -->
					<div class="min-w-0 flex-1 wrap-anywhere">
						<p class="font-medium">{toast.message}</p>
						{#if toast.suggestion}
							<p class="mt-1 text-sm text-fg-muted">{toast.suggestion}</p>
						{/if}
						{#if toast.action}
							<button type="button" class="button mt-2" onclick={() => act(toast)}>{toast.action.label}</button>
						{/if}
					</div>
					{@render dismissButton(toast)}
				</div>
			{/if}
		</div>
	{/each}
</div>

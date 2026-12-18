<script lang="ts">
	// What's new (section 6.6). From the Help menu and after an update: the changelog of the
	// version running, newest version first, each version's changes under the parts of the
	// app they touch, in the app's language where the changelog is translated. From the
	// offer of an update: the changes it brings (latest.json carries the latest
	// versions' changelog), with Update at the bottom. The newest version, the one running or
	// the one offered, starts open; the others show their number and headline until opened.
	import { X } from '@lucide/svelte';
	import { Dialog } from 'bits-ui';

	import { held } from '#lib/components/held.svelte.ts';
	import { APP_NAME, LOCALE } from '#lib/config.ts';
	import { update } from '#lib/features/update/update.svelte.ts';
	import { app } from '#lib/stores/app.svelte.ts';

	import { changesSince, hasChanges, loadChangelog, type Release } from './changelog.ts';
	import ReleaseEntry from './ReleaseEntry.svelte';

	let installed = $state<Release[] | null>(null);
	let failed = $state(false);
	let body: HTMLElement | null = $state(null);

	const incoming = $derived(app.whatsNewUpdate);
	const releases = $derived(incoming ? changesSince(incoming.notes, incoming.currentVersion) : installed);
	/** Update is offered while the update dialog still offers this version. */
	const canUpdate = $derived(
		incoming !== null && update.stage.kind === 'available' && update.stage.info.version === incoming.version
	);
	/** Whether the dialog shows Update: as it was while open, so that picking it does not
	 * take the button away from under the dialog as it closes. */
	const offered = held(() => (app.whatsNewOpen ? canUpdate : null));

	$effect(() => {
		if (!app.whatsNewOpen || incoming || installed) return;
		loadChangelog(LOCALE)
			.then((all) => {
				installed = all.filter(hasChanges);
				failed = false;
			})
			.catch(() => (failed = true));
	});

	/** The list takes the focus, so the keys scroll it at once; Tab then reaches the
	 * versions and the buttons. */
	function focusList(event: Event) {
		event.preventDefault();
		body?.focus({ preventScroll: true });
	}

	function startUpdate() {
		app.whatsNewOpen = false;
		void update.update();
	}
</script>

<Dialog.Root bind:open={app.whatsNewOpen}>
	<Dialog.Portal>
		<Dialog.Overlay class="dialog-overlay" />
		<Dialog.Content class={['dialog-content whats-new', releases?.length !== 1 && 'whats-new-tall']} onOpenAutoFocus={focusList}>
			<div class="whats-new-title">
				{#if incoming}
					<Dialog.Title class="whats-new-heading">What’s new in {APP_NAME} {incoming.version}</Dialog.Title>
				{:else}
					<Dialog.Title class="whats-new-heading">What’s new in {APP_NAME}</Dialog.Title>
				{/if}
			</div>
			<!-- Focusable so the keyboard can scroll it (a scrolling region). -->
			<!-- svelte-ignore a11y_no_noninteractive_tabindex -->
			<div bind:this={body} class="whats-new-body" tabindex="0" role="region" aria-label="Changes by version">
				{#if failed && !incoming}
					<p class="text-fg-muted">The list of changes could not be read.</p>
				{:else if releases}
					{#each releases as release, i (release.version)}
						<ReleaseEntry {release} startsOpen={i === 0} />
					{/each}
				{/if}
			</div>
			{#if offered.current}
				<div class="whats-new-footer">
					<button type="button" class="button button-primary" onclick={startUpdate}>Update</button>
				</div>
			{/if}
			<Dialog.Close class="icon-button dialog-close" aria-label="Close">
				<X size={16} aria-hidden="true" />
			</Dialog.Close>
		</Dialog.Content>
	</Dialog.Portal>
</Dialog.Root>

<script lang="ts">
	// Updating, from start to end in one dialog (ADR 0011): checking (from the Help menu),
	// the offer of a newer release with its headline, a link to What's new (section 6.6) and
	// a checkbox that turns the automatic check off, the download's progress, and the
	// restart. Everything is centred under the app's icon. A download can be hidden and goes
	// on meanwhile; the dialog comes back when it is done.
	import { AlertDialog } from 'bits-ui';
	import { tick, untrack } from 'svelte';

	import iconUrl from '#lib/assets/lectrix-icon.svg';
	import { held } from '#lib/components/held.svelte.ts';
	import { motionMs } from '#lib/components/panes.ts';
	import ProgressBar from '#lib/components/ProgressBar.svelte';
	import { APP_NAME } from '#lib/config.ts';
	import ChangeText from '#lib/features/changelog/ChangeText.svelte';
	import { changesSince } from '#lib/features/changelog/changelog.ts';
	import { signatures } from '#lib/features/fillsign/signatures.svelte.ts';
	import { scriptQuestions } from '#lib/features/forms/scripts.svelte.ts';
	import { fullscreen } from '#lib/features/fullscreen/fullscreen.svelte.ts';
	import { presentation } from '#lib/features/presentation/presentation.svelte.ts';
	import { app } from '#lib/stores/app.svelte.ts';

	import { downloadShare, downloadStatus, update } from './update.svelte.ts';

	const stage = $derived(update.stage.kind === 'idle' ? null : update.stage);
	/** It waits for another dialog to close (What's new, opened from its link, and the
	 * questions about unsaved changes before a restart are some), and for a presentation to
	 * end; unless the user just asked for it, for full screen to end too. */
	const busy = $derived(
		app.modalOpen ||
			scriptQuestions.current !== null ||
			signatures.dialog !== null ||
			presentation.on ||
			(fullscreen.on && !update.asked)
	);
	const open = $derived(stage !== null && !update.hidden && !busy);

	/** The stage on screen, which stays while the dialog goes. */
	const last = held(() => stage);
	const shown = $derived(last.current);
	const info = $derived(shown && shown.kind !== 'checking' ? shown.info : null);
	const changes = $derived(info ? changesSince(info.notes, info.currentVersion) : []);
	const headline = $derived(changes.find((r) => r.version === info?.version)?.intro ?? []);
	const share = $derived(shown?.kind === 'downloading' ? downloadShare(shown.progress) : null);

	let content = $state<HTMLElement | null>(null);

	/** The dialog takes the focus itself: it can come while someone types, and Space or Enter
	 * should pick nothing. */
	function focusDialog() {
		content?.focus({ preventScroll: true });
	}

	// From one stage to the next, the button pressed goes: the keyboard stays in the dialog.
	const kind = $derived(stage?.kind);
	$effect(() => {
		if (!kind || !open) return;
		void tick().then(() => {
			if (content?.dataset.state === 'open' && !content.contains(document.activeElement)) focusDialog();
		});
	});

	// And the dialog grows or shrinks from one stage's height to the next one's, both ways from
	// its middle. A change on the way goes on from the height it has reached.
	let resizing: Animation | null = null;
	$effect.pre(() => {
		if (!shown?.kind) return;
		const node = untrack(() => content);
		if (!node) return;
		const from = node.offsetHeight;
		void tick().then(() => {
			resizing?.cancel();
			const to = node.offsetHeight;
			if (!node.isConnected || from === to) return;
			resizing = node.animate([{ height: `${from}px` }, { height: `${to}px` }], { duration: motionMs(140), easing: 'ease-out' });
		});
	});

	function seeChanges() {
		if (!info) return;
		app.whatsNewUpdate = info;
		app.whatsNewOpen = true;
	}
</script>

<AlertDialog.Root
	{open}
	onOpenChange={(next) => {
		// (Escape. Going because another dialog opened is not an answer.)
		if (!next && open) update.dismiss();
	}}
>
	<AlertDialog.Portal>
		<AlertDialog.Overlay class="dialog-overlay" />
		<AlertDialog.Content
			bind:ref={content}
			class="dialog-content update-dialog"
			onOpenAutoFocus={(event) => {
				event.preventDefault();
				focusDialog();
			}}
		>
			{#if shown}
				<img src={iconUrl} alt="" width="72" height="72" class="update-icon" draggable="false" />
				<div aria-live="polite">
					<AlertDialog.Title id="update-title" class="update-title">
						{#if shown.kind === 'checking'}
							Checking for updates…
						{:else if shown.kind === 'available'}
							{APP_NAME} {shown.info.version} is available
						{:else if shown.kind === 'downloading'}
							Downloading {APP_NAME} {shown.info.version}
						{:else if shown.installed}
							{APP_NAME} {shown.info.version} is installed
						{:else}
							{APP_NAME} {shown.info.version} is ready to install
						{/if}
					</AlertDialog.Title>
					<AlertDialog.Description class="update-detail">
						{#if shown.kind === 'checking'}
							Asking GitHub for the latest release.
						{:else if shown.kind === 'ready'}
							{#if shown.installed}
								Restart {APP_NAME} to start using it.
							{:else}
								Restart {APP_NAME} to finish. If you restart later, it installs when you close {APP_NAME}.
							{/if}
						{:else}
							You have version {shown.info.currentVersion}.
						{/if}
					</AlertDialog.Description>
				</div>

				{#if shown.kind === 'available' || shown.kind === 'downloading'}
					{#each headline as line, i (i)}
						<p class="update-headline" data-update-headline><ChangeText {line} /></p>
					{/each}
					{#if changes.length > 0}
						<button type="button" class="notice-link mt-[10px]" onclick={seeChanges}>See what’s new</button>
					{/if}
				{/if}

				{#if shown.kind === 'checking'}
					<ProgressBar class="mt-[24px] w-full" label="Checking for updates" value={null} />
					<div class="update-actions">
						<button type="button" class="button" onclick={() => update.dismiss()}>Cancel</button>
					</div>
				{:else if shown.kind === 'available'}
					<div class="update-actions">
						<button type="button" class="button button-primary" onclick={() => void update.update()}>Update</button>
						<button type="button" class="button" onclick={() => update.dismiss()}>Not now</button>
					</div>
					<label class="update-mute">
						<input
							type="checkbox"
							checked={update.muted}
							onchange={(e) => void update.setMuted(e.currentTarget.checked)}
							data-update-mute
						/>
						Don’t ask again for future versions
					</label>
				{:else if shown.kind === 'downloading'}
					<ProgressBar class="mt-[24px] w-full" label="Download progress" value={share === null ? null : share * 100} />
					<p class="mt-[8px] text-sm text-fg-muted tabular-nums">{shown.stopping ? 'Stopping…' : downloadStatus(shown.progress)}</p>
					<div class="update-actions">
						<button type="button" class="button" disabled={shown.stopping} onclick={() => update.dismiss()}>Hide</button>
						<button type="button" class="button" disabled={shown.stopping} onclick={() => void update.stop()}>Stop</button>
					</div>
				{:else}
					<div class="update-actions">
						<button type="button" class="button button-primary" disabled={shown.restarting} onclick={() => void update.restart()}>
							Restart now
						</button>
						<button type="button" class="button" disabled={shown.restarting} onclick={() => update.dismiss()}>Later</button>
					</div>
				{/if}
			{/if}
		</AlertDialog.Content>
	</AlertDialog.Portal>
</AlertDialog.Root>

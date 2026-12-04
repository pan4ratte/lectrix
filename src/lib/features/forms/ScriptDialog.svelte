<script lang="ts">
	// What a form's script asks (section 6.15, ADR 0039): a message, which the script waits
	// on, with its buttons and its checkbox if it has one; or whether to open a web page. Its
	// heading says it comes from the form, so a script can't pass its words off as Lectrix's.
	import { CircleAlert, CircleHelp, Globe, Info, TriangleAlert } from '@lucide/svelte';
	import { AlertDialog } from 'bits-ui';

	import { held } from '#lib/components/held.svelte.ts';

	import { alertButtons, answerAlert, answerLink, scriptQuestions } from './scripts.svelte.ts';

	const request = $derived(scriptQuestions.current);
	/** The question on screen: the one last asked, which stays while the dialog goes. */
	const asked = held(() => scriptQuestions.current);
	const shown = $derived(asked.current);
	const alertGroup = $derived(shown?.kind === 'alert' ? alertButtons(shown.alert.buttons) : null);

	let checked = $state(false);
	$effect(() => {
		if (request?.kind === 'alert') checked = request.alert.checked;
	});

	/** Escape, or the dialog closed otherwise: answered as Acrobat answers a closed message. */
	function closed() {
		if (!request) return;
		if (request.kind === 'alert') answerAlert(request, alertButtons(request.alert.buttons).closed, checked);
		else answerLink(request, false);
	}
</script>

<AlertDialog.Root
	open={request !== null}
	onOpenChange={(open) => {
		if (!open) closed();
	}}
>
	<AlertDialog.Portal>
		<AlertDialog.Overlay class="dialog-overlay" />
		<AlertDialog.Content class="dialog-content w-[440px]" data-script-dialog>
			{#if shown?.kind === 'alert'}
				{@const icon = shown.alert.icon}
				<div class="flex items-start gap-3">
					<span class={['mt-0.5 shrink-0', icon === 'error' || icon === 'warning' ? 'text-danger' : 'text-accent']} aria-hidden="true">
						{#if icon === 'error'}
							<CircleAlert size={22} />
						{:else if icon === 'warning'}
							<TriangleAlert size={22} />
						{:else if icon === 'question'}
							<CircleHelp size={22} />
						{:else}
							<Info size={22} />
						{/if}
					</span>
					<div class="min-w-0 flex-1">
						<AlertDialog.Title class="text-base font-semibold">Message from the form</AlertDialog.Title>
						<p class="truncate text-sm text-fg-muted">
							{shown.name}{shown.alert.title ? ` · ${shown.alert.title}` : ''}
						</p>
						<AlertDialog.Description class="mt-3 max-h-[50vh] overflow-x-hidden overflow-y-auto break-words whitespace-pre-wrap select-text">
							{shown.alert.message}
						</AlertDialog.Description>
						{#if shown.alert.checkBox !== null}
							<label class="mt-3 flex items-start gap-2">
								<input type="checkbox" class="mt-1" bind:checked />
								<span>{shown.alert.checkBox}</span>
							</label>
						{/if}
					</div>
				</div>
				<div class="mt-6 flex justify-end gap-2">
					{#each alertGroup?.buttons ?? [] as button, i (button.id)}
						<!-- (Once answered, the question is gone, and a second press does nothing.) -->
						<button
							type="button"
							class="button"
							class:button-primary={i === 0}
							onclick={() => request?.kind === 'alert' && answerAlert(request, button.id, checked)}
						>
							{button.label}
						</button>
					{/each}
				</div>
			{:else if shown?.kind === 'link'}
				<div class="flex items-start gap-3">
					<span class="mt-0.5 shrink-0 text-accent" aria-hidden="true"><Globe size={22} /></span>
					<div class="min-w-0 flex-1">
						<AlertDialog.Title class="text-base font-semibold">Open {shown.link.site}?</AlertDialog.Title>
						<AlertDialog.Description class="mt-2">
							<p>The form in {shown.name} wants to open this page in your browser:</p>
							<p class="mt-2 max-h-24 overflow-x-hidden overflow-y-auto text-sm break-all text-fg-muted select-text">{shown.link.url}</p>
						</AlertDialog.Description>
					</div>
				</div>
				<div class="mt-6 flex justify-end gap-2">
					<button type="button" class="button button-primary" onclick={() => request?.kind === 'link' && answerLink(request, true)}>Open</button>
					<button type="button" class="button" onclick={() => request?.kind === 'link' && answerLink(request, false)}>Cancel</button>
				</div>
			{/if}
		</AlertDialog.Content>
	</AlertDialog.Portal>
</AlertDialog.Root>

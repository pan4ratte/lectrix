<script lang="ts">
	// Asks for the password of an encrypted document (section 5.4), to open it, to remove
	// the password (Unlock, ADR 0025) or to change its protection (Protect, ADR 0026).
	import { CircleAlert, Lock } from '@lucide/svelte';
	import { Dialog } from 'bits-ui';

	import { PLATFORM } from '#lib/platform.ts';
	import { app } from '#lib/stores/app.svelte.ts';

	import { held } from './held.svelte.ts';

	/** The password asked for now. */
	const asked = $derived(app.passwordPrompts[0] ?? null);
	/** What the dialog shows: the one last asked for, which stays while the dialog goes. */
	const last = held(() => asked);
	const prompt = $derived(last.current);
	let password = $state('');

	function submit(event: SubmitEvent) {
		event.preventDefault();
		if (!asked) return;
		const value = password;
		password = '';
		void app.submitPassword(asked.token, value);
	}

	function cancel() {
		if (!asked) return;
		password = '';
		void app.submitPassword(asked.token, null);
	}
</script>

<Dialog.Root
	open={asked !== null}
	onOpenChange={(open) => {
		if (!open) cancel();
	}}
>
	<Dialog.Portal>
		<Dialog.Overlay class="dialog-overlay" />
		<Dialog.Content class="dialog-content w-[400px]">
			{#if prompt}
				<div class="flex items-center gap-2">
					<Lock size={18} aria-hidden="true" />
					<Dialog.Title class="question-title">Password required</Dialog.Title>
				</div>
				<Dialog.Description class="mt-[8px]">
					{prompt.purpose === 'unlock'
						? `${prompt.name} is protected. Enter its password to remove it.`
						: prompt.purpose === 'protect'
							? `${prompt.name} is protected. Enter its password to change its protection.`
							: prompt.purpose === 'compress'
								? `${prompt.name} is protected. Enter its password to compress it.`
								: `${prompt.name} is protected. Enter its password to open it.`}
				</Dialog.Description>
				<form class="mt-[16px]" onsubmit={submit}>
					<input
						type="password"
						class={['field h-[32px] w-full', prompt.retry && 'field-invalid']}
						bind:value={password}
						aria-label="Password"
						aria-invalid={prompt.retry}
						aria-describedby={prompt.retry ? 'password-refused' : undefined}
						autocomplete="off"
					/>
					{#if prompt.retry}
						<p id="password-refused" class="mt-[8px] flex items-center gap-[6px] text-[13px] leading-[18px] text-danger" role="alert">
							<CircleAlert size={14} aria-hidden="true" class="shrink-0" />
							That password didn’t open it. Try again.
						</p>
					{/if}
					<!-- As in the questions: the action, then Cancel; on macOS the main button is at the right. -->
					<div class={['question-buttons', PLATFORM === 'macos' && 'flex-row-reverse justify-start']}>
						<button type="submit" class="button button-primary">
							{prompt.purpose === 'unlock'
								? 'Unlock'
								: prompt.purpose === 'protect' || prompt.purpose === 'compress'
									? 'Continue'
									: 'Open'}
						</button>
						<button type="button" class="button" onclick={cancel}>Cancel</button>
					</div>
				</form>
			{/if}
		</Dialog.Content>
	</Dialog.Portal>
</Dialog.Root>

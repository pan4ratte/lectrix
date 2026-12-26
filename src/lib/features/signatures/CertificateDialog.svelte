<script lang="ts">
	// A signer's certificate (section 6.17): who it names, who issued it, how long it holds
	// and its fingerprint, with Trust this certificate for one that nothing else vouches for,
	// and Stop trusting for one the user trusts.
	import { Dialog } from 'bits-ui';

	import { held } from '#lib/components/held.svelte.ts';
	import { app } from '#lib/stores/app.svelte.ts';

	import { trustCertificate } from './check.svelte.ts';
	import { grouped, longDate } from './signatures.ts';

	const request = $derived(app.certificateRequest);
	/** What the dialog shows, which stays while it goes. */
	const shown = held(() => app.certificateRequest);
	const certificate = $derived(shown.current?.certificate ?? null);
	/** Trusting it can change what is said of the signer: nothing else vouches for them, or
	 * the user's trust is all there is. */
	const canTrust = $derived(shown.current?.identity === 'unknown' && !certificate?.trustedByUser);
	let working = $state(false);

	function close() {
		app.certificateRequest = null;
	}

	async function trust(trusted: boolean) {
		if (!certificate || working) return;
		working = true;
		const done = await trustCertificate(certificate.fingerprint, trusted);
		working = false;
		if (done) close();
	}
</script>

<Dialog.Root
	open={request !== null}
	onOpenChange={(open) => {
		if (!open) close();
	}}
>
	<Dialog.Portal>
		<Dialog.Overlay class="dialog-overlay" />
		<Dialog.Content class="dialog-content w-[520px]" data-certificate-dialog>
			{#if certificate}
				<Dialog.Title class="text-base font-semibold break-words">{certificate.name}</Dialog.Title>
				<Dialog.Description class="mt-1 text-[13px] text-fg-muted">
					{certificate.selfSigned
						? 'A certificate its owner made themselves.'
						: `A certificate issued by ${certificate.issuer}.`}
				</Dialog.Description>
				<dl class="properties-grid mt-4">
					{#if certificate.organization}
						<dt>Organization</dt>
						<dd>{certificate.organization}</dd>
					{/if}
					{#if certificate.email}
						<dt>Email</dt>
						<dd class="select-text">{certificate.email}</dd>
					{/if}
					<dt>Issued by</dt>
					<dd>{certificate.selfSigned ? 'Its owner' : certificate.issuer}</dd>
					<dt>Valid</dt>
					<dd>{longDate(certificate.validFrom)} – {longDate(certificate.validTo)}</dd>
					<dt>Key</dt>
					<dd>{certificate.key}</dd>
					<dt>Serial number</dt>
					<dd class="font-mono text-[12px] select-text">{certificate.serial.toUpperCase()}</dd>
					<dt class="self-start">Fingerprint (SHA-256)</dt>
					<dd class="font-mono text-[12px] select-text">{grouped(certificate.fingerprint)}</dd>
				</dl>
				{#if canTrust}
					<p class="setting-note mt-4">
						Trust it only if you know it is theirs: ask them, by phone or in person, to read out its fingerprint. Then every
						signature made with it shows as confirmed. Settings lists the certificates you trust.
					</p>
				{:else if certificate.trustedByUser}
					<p class="setting-note mt-4">You trust this certificate, so signatures made with it show as confirmed.</p>
				{/if}
				<div class="mt-6 flex justify-end gap-2">
					{#if canTrust}
						<button type="button" class="button" disabled={working} onclick={() => void trust(true)}>Trust this certificate</button>
					{:else if certificate.trustedByUser}
						<button type="button" class="button" disabled={working} onclick={() => void trust(false)}>Stop trusting</button>
					{/if}
					<button type="button" class="button button-primary" onclick={close}>Close</button>
				</div>
			{/if}
		</Dialog.Content>
	</Dialog.Portal>
</Dialog.Root>

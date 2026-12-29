<script lang="ts">
	// Settings > Forms and signatures (section 6.17): the certificates the user trusts besides those
	// the system does, each with a button to stop trusting it. They are added from a signed
	// document, where they are seen in use.
	import { FileBadge } from '@lucide/svelte';

	import { listTrustedCertificates, toAppError, type CertificateInfo } from '#lib/ipc/index.ts';
	import { app } from '#lib/stores/app.svelte.ts';

	import { trust, trustCertificate } from './check.svelte.ts';
	import { longDate } from './signatures.ts';

	let list = $state.raw<CertificateInfo[] | null>(null);

	$effect(() => {
		void trust.version;
		listTrustedCertificates().then(
			(found) => (list = found),
			(e: unknown) => app.showError(toAppError(e))
		);
	});

	async function remove(certificate: CertificateInfo) {
		list = (await trustCertificate(certificate.fingerprint, false)) ?? list;
	}
</script>

<section class="settings-section" id="setting-trustedCertificates" aria-label="Trusted certificates">
	<div class="settings-section-head">
		<div class="min-w-0 flex-1">
			<h3 class="settings-section-title">Trusted certificates</h3>
			<p class="setting-note">Signatures made with these show as confirmed, as do those this computer trusts.</p>
		</div>
	</div>
	{#if list?.length === 0}
		<div class="setting-card setting-empty" data-no-trusted-certificates>
			<span class="setting-empty-icon"><FileBadge size={18} aria-hidden="true" /></span>
			<div class="flex min-w-0 flex-col gap-px">
				<span class="setting-label">None added yet</span>
				<span class="setting-note">Open a document signed with the certificate, then choose Certificate… in its Signatures panel.</span>
			</div>
		</div>
	{:else if list}
		<ul class="setting-card" aria-label="Trusted certificates">
			{#each list as c (c.fingerprint)}
				<li class="setting-row" data-trusted-certificate={c.name}>
					<div class="flex min-w-0 flex-1 flex-col gap-px">
						<span class="setting-label break-words">{c.name}</span>
						<span class="setting-note">
							{c.selfSigned ? 'Made by its owner' : `Issued by ${c.issuer}`}, valid until {longDate(c.validTo)}
						</span>
					</div>
					<button type="button" class="button" aria-label="Stop trusting {c.name}" onclick={() => void remove(c)}>Stop trusting</button>
				</li>
			{/each}
		</ul>
	{/if}
</section>

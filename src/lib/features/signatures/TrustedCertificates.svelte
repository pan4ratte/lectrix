<script lang="ts">
	// Settings > Signatures (section 6.17): the certificates the user trusts besides those
	// the system does, each with a button to stop trusting it. They are added from a signed
	// document, where they are seen in use.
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

<section class="settings-section" aria-label="Trusted certificates">
	<h3 class="settings-section-title">Trusted certificates</h3>
	<p class="setting-note">
		Signatures made with these show as confirmed, as do those of the authorities this computer trusts. To add one, open a
		document signed with it, and choose Certificate… in its Signatures panel.
	</p>
	{#if list?.length === 0}
		<p class="mt-3 text-[13px] text-fg-muted" data-no-trusted-certificates>You haven’t added any.</p>
	{:else if list}
		<ul class="flex flex-col" aria-label="Trusted certificates">
			{#each list as c (c.fingerprint)}
				<li class="setting-row" data-trusted-certificate={c.name}>
					<div class="flex min-w-0 flex-1 flex-col gap-0.5">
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

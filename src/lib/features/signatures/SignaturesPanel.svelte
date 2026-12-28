<script lang="ts">
	// The Signatures panel (section 6.17), offered for signed documents: each signature in
	// the order they were made, with the two answers (the document, the signer), the time and
	// whose clock it is from, the reason and place given, and what changed after it. A
	// signature and a change lead to their place in the document.
	import { FileClock, LoaderCircle, MapPin, PenLine, ShieldQuestion } from '@lucide/svelte';

	import PanelEmpty from '#lib/components/PanelEmpty.svelte';
	import { pageName } from '#lib/features/viewer/pagebox.ts';
	import type { SignatureInfo } from '#lib/ipc/index.ts';
	import { app } from '#lib/stores/app.svelte.ts';
	import type { DocTab } from '#lib/stores/doc.svelte.ts';

	import { askAgain, checkAgain, viewSignedVersion } from './check.svelte.ts';
	import { changeText, documentText, identityText, kindText, lookupText, permissionText, signerName, timeText, toneOf } from './signatures.ts';
	import ToneIcon from './ToneIcon.svelte';

	let { tab }: { tab: DocTab } = $props();

	const list = $derived(tab.doc.signatures);
	const name = (page: number) => pageName(page, tab.displayLabels);

	function show(s: SignatureInfo) {
		if (s.page === null) return;
		if (s.rect) tab.viewer?.reveal(s.page, s.rect, { smooth: true });
		else tab.viewer?.goTo({ page: s.page, offset: 0 });
	}

	const goTo = (page: number) => tab.viewer?.goTo({ page, offset: 0 });
</script>

{#if tab.doc.signaturesFailed}
	<PanelEmpty icon={ShieldQuestion} heading="Signatures not checked">
		Lectrix couldn’t read the file to check them.
		{#snippet action()}
			<button type="button" class="button" onclick={() => checkAgain(tab.doc)}>Check again</button>
		{/snippet}
	</PanelEmpty>
{:else if !list}
	<PanelEmpty icon={LoaderCircle} heading="Checking the signatures…" />
{:else if list.length === 0}
	<PanelEmpty icon={PenLine} heading="No signatures">No signature could be found in this document.</PanelEmpty>
{:else}
	<div class="flex h-full flex-col overflow-x-hidden overflow-y-auto">
		{#if tab.state.dirty}
			<p class="border-b border-line bg-info-bg px-3 py-2 text-[12px]" role="status">
				Your changes are not saved yet: this is about the file as it was last saved.
			</p>
		{/if}
		<ul aria-label="Signatures">
			{#each list as s (s.end + s.name)}
				{@const tone = toneOf(s)}
				{@const identity = identityText(s)}
				{@const lookup = lookupText(s)}
				{@const time = timeText(s)}
				{@const allows = permissionText(s)}
				<li class="signature" data-signature={s.name} data-tone={tone}>
					<svelte:element
						this={s.page === null ? 'div' : 'button'}
						{...s.page === null ? {} : { type: 'button' }}
						class="signature-head"
						data-tip={s.page === null ? undefined : 'Show it in the document'}
						onclick={s.page === null ? undefined : () => show(s)}
						role={s.page === null ? 'group' : undefined}
					>
						<ToneIcon {tone} size={18} class="mt-[1px]" />
						<span class="min-w-0">
							<span class="signature-name">{signerName(s)}</span>
							<span class="signature-kind">
								{kindText(s)}{#if s.page !== null}, page {name(s.page)}{/if}{#if !s.rect && s.kind !== 'timestamp'}, invisible{/if}
							</span>
						</span>
					</svelte:element>
					<div class="signature-body">
						<p>{documentText(s)}</p>
						{#if identity}<p>{identity}</p>{/if}
						{#if lookup}<p data-lookup={s.pending ? 'pending' : s.lookup}>{lookup}</p>{/if}
						{#if s.weak}
							<p>It was signed with SHA-1, an old method with which signatures can be forged.</p>
						{/if}
						{#if allows}<p>{allows}</p>{/if}
						{#if time}
							<p class="signature-detail"><FileClock size={14} aria-hidden="true" /><span>{time}</span></p>
						{/if}
						{#if s.reason}
							<p class="signature-detail"><PenLine size={14} aria-hidden="true" /><span>Reason: {s.reason}</span></p>
						{/if}
						{#if s.location}
							<p class="signature-detail"><MapPin size={14} aria-hidden="true" /><span>Place: {s.location}</span></p>
						{/if}
						{#if s.changes.length > 0}
							<div>
								<h3 class="signature-changes-title">Changed after it</h3>
								<ul class="signature-changes" aria-label="Changed after it">
									{#each s.changes as c, i (i)}
										{@const page = c.page}
										<li class:text-danger={!c.allowed}>
											{#if page !== null && page < tab.pageCount}
												<button type="button" class="signature-change" onclick={() => goTo(page)}>{changeText(c, name)}</button>
											{:else}
												{changeText(c, name)}
											{/if}
											{#if !c.allowed}<span class="sr-only">(not allowed)</span>{/if}
										</li>
									{/each}
								</ul>
							</div>
						{/if}
						<div class="mt-1 flex flex-wrap gap-2">
							{#if s.certificate}
								{@const certificate = s.certificate}
								<button
									type="button"
									class="button h-7 text-[12px]"
									onclick={() => (app.certificateRequest = { certificate, identity: s.identity })}
								>
									Certificate…
								</button>
							{/if}
							{#if s.identity === 'trusted' && s.lookup === 'noAnswer'}
								<button type="button" class="button h-7 text-[12px]" onclick={() => void askAgain(tab.doc)}>Look it up again</button>
							{/if}
							{#if s.later && s.document !== 'invalid' && s.fault !== 'damaged'}
								<button type="button" class="button h-7 text-[12px]" onclick={() => void viewSignedVersion(tab, s.end)}>
									View signed version
								</button>
							{/if}
						</div>
					</div>
				</li>
			{/each}
		</ul>
	</div>
{/if}

<script lang="ts">
	// Signing with a certificate (section 6.17, ADR 0052 and 0053): the certificate, a file with
	// its password or one Windows keeps, the reason and the place, how the signature will
	// look, as Rust draws it, and whether it certifies the document.
	// Sign and save asks where: the Save dialog opens beside the document, with a name of its
	// own. A certificate can be made here too, in the dialog's second step. Passwords stay in
	// this dialog until it closes; Rust keeps none.
	import { FolderOpen, Plus, Trash } from '@lucide/svelte';
	import { Dialog } from 'bits-ui';
	import { untrack } from 'svelte';

	import Dropdown from '#lib/components/Dropdown.svelte';
	import { held } from '#lib/components/held.svelte.ts';
	import Segmented from '#lib/components/Segmented.svelte';
	import SwitchRow from '#lib/components/SwitchRow.svelte';
	import { signatures } from '#lib/features/fillsign/signatures.svelte.ts';
	import PasswordField from '#lib/features/protect/PasswordField.svelte';
	import {
		createSigningCertificate,
		forgetSigningCertificate,
		listSigningCertificates,
		openSigningCertificate,
		pickSigningCertificate,
		previewSignature,
		toAppError,
		type SigningCertificate,
		type SignLook
	} from '#lib/ipc/index.ts';
	import { app } from '#lib/stores/app.svelte.ts';

	import { signAndSave } from './sign.ts';
	import {
		ALLOWED_AFTER,
		YEARS,
		certificateInput,
		certificateLabels,
		certificateNote,
		certificateProblems,
		emptyCertificate,
		placeText,
		timeServerHost,
		timeServerText
	} from './signing.ts';

	const request = $derived(app.signRequest);
	/** What the dialog shows, which stays while it goes. */
	const shown = held(() => app.signRequest);
	const place = $derived(shown.current?.place ?? null);
	const size = $derived(shown.current?.size ?? null);

	let certificates = $state.raw<SigningCertificate[]>([]);
	let picked = $state('');
	let password = $state('');
	let reason = $state('');
	let location = $state('');
	/** What shows large; kept for the next signature, until Lectrix closes. */
	let large = $state<'name' | 'drawn'>('name');
	let details = $state(true);
	let certifying = $state(false);
	let allowed = $state(2);
	let creating = $state(false);
	let draft = $state(emptyCertificate());
	let busy = $state(false);
	let error = $state('');
	let passwordError = $state('');
	/** The file and password found to go together. */
	let opened = $state('');

	const certificate = $derived(certificates.find((c) => c.id === picked) ?? null);
	/** One in a file has a password; for one Windows keeps, Windows asks what it needs. */
	const file = $derived(certificate?.source === 'file' ? certificate : null);
	const labels = $derived(certificateLabels(certificates));
	const note = $derived(certificate ? certificateNote(certificate) : null);
	const timeServer = $derived(app.settings?.timeServer ?? '');
	/** Only the first signature of a document can certify it. */
	const certifiable = $derived(shown.current !== null && !shown.current.tab.fileFlags.signed);
	const ink = $derived(large === 'drawn' ? signatures.of('signature') : null);
	const look = $derived<SignLook>({ reason, location, ink, details, offset: -new Date().getTimezoneOffset() });
	const problems = $derived(certificateProblems(draft));
	const input = $derived(certificateInput(draft));
	/** Something must show in a visible signature: with the drawing and the name both there,
	 * the details can go. */
	const ready = $derived(certificate !== null && !note?.blocks && !busy);

	// Each time it opens: the certificate used last, nothing typed.
	$effect(() => {
		if (!request) return;
		untrack(() => {
			clear();
			void signatures.load();
			void load();
		});
	});

	function clear() {
		password = '';
		reason = '';
		location = '';
		certifying = false;
		allowed = 2;
		creating = false;
		draft = emptyCertificate();
		error = '';
		passwordError = '';
		opened = '';
		busy = false;
	}

	function close() {
		if (busy) return;
		app.signRequest = null;
		// The passwords go no further.
		clear();
	}

	function fail(e: unknown) {
		const err = toAppError(e);
		// Windows' question for a PIN was refused: that is an answer, not a problem.
		if (err.code === 'cancelled') return;
		const text = err.suggestion ? `${err.message} ${err.suggestion}` : err.message;
		if (err.code === 'wrongPassword') {
			passwordError = err.message;
			document.getElementById('sign-password')?.focus();
		} else {
			error = text;
		}
	}

	function take(list: SigningCertificate[]) {
		certificates = list;
		if (!list.some((c) => c.id === picked)) picked = list[0]?.id ?? '';
	}

	async function load() {
		try {
			take(await listSigningCertificates());
		} catch (e) {
			fail(e);
		}
	}

	function forgetTyped() {
		password = '';
		passwordError = '';
		error = '';
		opened = '';
	}

	async function choose() {
		error = '';
		try {
			const list = await pickSigningCertificate();
			if (!list) return;
			forgetTyped();
			certificates = list;
			picked = list[0]?.id ?? '';
			document.getElementById('sign-password')?.focus();
		} catch (e) {
			fail(e);
		}
	}

	async function forget() {
		if (!file) return;
		try {
			const list = await forgetSigningCertificate(file.id);
			forgetTyped();
			take(list);
		} catch (e) {
			fail(e);
		}
	}

	/** Tries the password once it is typed: then the certificate, and the look, are known. */
	async function tryPassword() {
		const key = `${picked}\n${password}`;
		if (!file || !password || busy || opened === key) return;
		passwordError = '';
		try {
			const list = await openSigningCertificate(picked, password);
			if (key !== `${picked}\n${password}`) return;
			opened = key;
			certificates = list;
		} catch (e) {
			if (key === `${picked}\n${password}`) {
				const err = toAppError(e);
				if (err.code === 'wrongPassword') passwordError = err.message;
				else error = err.suggestion ? `${err.message} ${err.suggestion}` : err.message;
			}
		}
	}

	async function create() {
		if (!input || busy) return;
		busy = true;
		error = '';
		const made = input.password;
		try {
			const list = await createSigningCertificate(input);
			if (list) {
				certificates = list;
				picked = list[0]?.id ?? '';
				forgetTyped();
				password = made;
				opened = `${picked}\n${password}`;
				creating = false;
				draft = emptyCertificate();
			}
		} catch (e) {
			fail(e);
		} finally {
			busy = false;
		}
	}

	async function sign() {
		const current = request;
		if (!current || !certificate || !ready) return;
		busy = true;
		error = '';
		passwordError = '';
		try {
			const done = await signAndSave(
				current.tab,
				{
					certificate: certificate.id,
					password,
					place: current.place,
					look,
					certify: certifiable && certifying ? allowed : null,
					anyway: current.anyway,
					timeStamp: true,
					again: false
				},
				timeServerHost(certificate, timeServer)
			);
			busy = false;
			if (done) close();
		} catch (e) {
			busy = false;
			fail(e);
		}
	}

	function submit(event: SubmitEvent) {
		event.preventDefault();
		if (creating) void create();
		else void sign();
	}

	function chooseLarge(value: string) {
		if (value === 'name') large = 'name';
		else if (signatures.of('signature')) large = 'drawn';
		else signatures.make('signature', () => (large = 'drawn'));
	}

	// ----- the preview -----

	/** The box the look is shown in, in CSS pixels. */
	const PREVIEW = [456, 110] as const;
	const zoom = $derived(size ? Math.min(PREVIEW[0] / size[0], PREVIEW[1] / size[1]) : 1);
	let picture = $state<string | null>(null);
	let pictureError = $state('');
	let asked = 0;

	$effect(() => {
		const wanted = look;
		const from = certificate?.name ? certificate.id : null;
		const [w, h] = size ?? [0, 0];
		const scale = zoom * (window.devicePixelRatio || 1);
		if (!request || creating || !from || !w) {
			picture = null;
			pictureError = '';
			return;
		}
		const n = ++asked;
		const timer = setTimeout(async () => {
			try {
				const png = await previewSignature(from, wanted, w, h, scale);
				if (n !== asked) return;
				picture = png;
				pictureError = '';
			} catch (e) {
				if (n !== asked) return;
				const err = toAppError(e);
				picture = null;
				pictureError = err.suggestion ? `${err.message} ${err.suggestion}` : err.message;
			}
		}, 120);
		return () => clearTimeout(timer);
	});
</script>

<Dialog.Root
	open={request !== null}
	onOpenChange={(open) => {
		if (!open) close();
	}}
>
	<Dialog.Portal>
		<Dialog.Overlay class="dialog-overlay" />
		<Dialog.Content
			class="dialog-content sign-dialog w-[520px]"
			onCloseAutoFocus={(event) => {
				event.preventDefault();
				shown.current?.tab.viewer?.focus();
			}}
			data-sign-dialog
		>
			<Dialog.Title class="text-base font-semibold">{creating ? 'Create a certificate' : 'Sign with a certificate'}</Dialog.Title>
			<Dialog.Description class="mt-1 text-[13px] text-fg-muted">
				{#if creating}
					A certificate you make yourself proves that a document hasn’t changed since you signed it. Others see you as an
					unconfirmed signer until they trust the certificate.
				{:else if place}
					{placeText(place, shown.current?.field ?? null)}
				{/if}
			</Dialog.Description>
			<form class="mt-4 flex flex-col gap-3 text-[13px]" onsubmit={submit}>
				{#if creating}
					<label class="flex flex-col gap-1">
						Your name
						<!-- svelte-ignore a11y_autofocus -->
						<input class="field h-[32px]" bind:value={draft.name} maxlength="64" autofocus data-new-certificate="name" />
					</label>
					<div class="grid grid-cols-2 gap-3">
						<label class="flex flex-col gap-1">
							Organization (optional)
							<input class="field h-[32px]" bind:value={draft.organization} maxlength="64" data-new-certificate="organization" />
						</label>
						<label class="flex flex-col gap-1">
							Email (optional)
							<input
								class="field h-[32px]"
								type="text"
								inputmode="email"
								bind:value={draft.email}
								maxlength="128"
								spellcheck="false"
								aria-invalid={problems.email !== null}
								data-new-certificate="email"
							/>
						</label>
					</div>
					{#if problems.email}<p class="text-danger" role="alert">{problems.email}</p>{/if}
					<div class="flex items-center justify-between">
						<span id="certificate-years">Valid for</span>
						<Dropdown
							class="h-[32px] w-[140px]"
							label="Valid for"
							value={draft.years}
							options={YEARS.map((y) => ({ value: y as number, label: y === 1 ? '1 year' : `${y} years` }))}
							onchange={(y) => (draft.years = y)}
						/>
					</div>
					<div class="grid grid-cols-2 gap-3">
						<div class="flex flex-col gap-1">
							<label for="certificate-password">Password for its file</label>
							<PasswordField id="certificate-password" name="certificate" bind:value={draft.password} invalid={problems.password !== null} />
						</div>
						<div class="flex flex-col gap-1">
							<label for="certificate-again">Password again</label>
							<PasswordField id="certificate-again" name="certificate-again" bind:value={draft.again} invalid={problems.again !== null} />
						</div>
					</div>
					{#if problems.password ?? problems.again}<p class="text-danger" role="alert">{problems.password ?? problems.again}</p>{/if}
					<p class="setting-note">
						Keep the file and its password to yourself: whoever has both can sign in your name. Lectrix remembers where the file
						is, never the password, and nobody can recover it.
					</p>
				{:else}
					<div class="flex flex-col gap-1">
						<span id="sign-certificate">Certificate</span>
						<div class="flex items-center gap-2">
							{#if certificates.length}
								<div class="min-w-0 flex-1" data-sign-certificate>
									<Dropdown
										class="h-[32px] w-full"
										label="Certificate"
										value={picked}
										options={certificates.map((c, i) => ({ value: c.id, label: labels[i]! }))}
										onchange={(id) => {
											picked = id;
											forgetTyped();
										}}
									/>
								</div>
								{#if file}
									<button
										type="button"
										class="icon-button"
										aria-label="Take the certificate off the list"
										data-tip="Take it off the list; the file stays where it is"
										onclick={() => void forget()}
									>
										<Trash size={16} aria-hidden="true" />
									</button>
								{/if}
							{:else}
								<p class="flex-1 text-fg-muted">Choose a certificate file (.pfx or .p12), or create one.</p>
							{/if}
							<button type="button" class="button gap-1" onclick={() => void choose()} data-sign-choose>
								<FolderOpen size={16} aria-hidden="true" />Choose…
							</button>
							<button
								type="button"
								class="button gap-1"
								onclick={() => {
									creating = true;
									error = '';
								}}
								data-sign-create
							>
								<Plus size={16} aria-hidden="true" />Create…
							</button>
						</div>
						{#if note}
							<p class={note.blocks ? 'text-danger' : 'setting-note'} role={note.blocks ? 'alert' : undefined}>{note.text}</p>
						{/if}
					</div>
					{#if file}
						<!-- svelte-ignore a11y_no_static_element_interactions -->
						<div class="flex flex-col gap-1" onfocusout={() => void tryPassword()}>
							<label for="sign-password">Password of the certificate file</label>
							<PasswordField id="sign-password" name="sign" bind:value={password} invalid={passwordError !== ''} />
							{#if passwordError}<p class="text-danger" role="alert" data-sign-password-error>{passwordError}</p>{/if}
						</div>
					{/if}
					<div class="grid grid-cols-2 gap-3">
						<label class="flex flex-col gap-1">
							Reason (optional)
							<input class="field h-[32px]" bind:value={reason} maxlength="200" data-sign-reason />
						</label>
						<label class="flex flex-col gap-1">
							Location (optional)
							<input class="field h-[32px]" bind:value={location} maxlength="200" data-sign-location />
						</label>
					</div>
					{#if size}
						<div class="flex items-center justify-between gap-3">
							<span id="sign-large">Show</span>
							<div class="flex items-center gap-2">
								{#if large === 'drawn'}
									<button type="button" class="button h-[28px]" onclick={() => signatures.make('signature')}>Change…</button>
								{/if}
								<Segmented
									value={large}
									options={[
										{ value: 'name', label: 'My name' },
										{ value: 'drawn', label: 'My signature' }
									]}
									onchange={chooseLarge}
									labelledby="sign-large"
								/>
							</div>
						</div>
						<SwitchRow label="Details" detail="Name, date, reason and location, in small type" checked={details} onchange={(on) => (details = on)} />
						<div class="sign-preview" style:height="{PREVIEW[1] + 16}px" data-sign-preview={picture ? 'shown' : 'none'}>
							{#if picture}
								<img
									src="data:image/png;base64,{picture}"
									alt="How the signature will look"
									style:width="{size[0] * zoom}px"
									style:height="{size[1] * zoom}px"
								/>
							{:else if pictureError}
								<p class="text-danger" role="alert">{pictureError}</p>
							{:else if certificate}
								<p class="text-fg-muted">Type the certificate’s password to see how the signature will look.</p>
							{:else}
								<p class="text-fg-muted">How the signature will look shows here.</p>
							{/if}
						</div>
					{/if}
					{#if certifiable}
						<SwitchRow
							label="Certify the document"
							detail="Any change you don’t allow shows as breaking your signature"
							checked={certifying}
							onchange={(on) => (certifying = on)}
						/>
						{#if certifying}
							<div class="flex items-center justify-between gap-3" data-sign-allowed>
								<span>Allowed afterwards</span>
								<Dropdown class="h-[32px] w-[240px]" label="Allowed afterwards" bind:value={allowed} options={ALLOWED_AFTER} />
							</div>
						{/if}
					{/if}
					<p class="setting-note" data-sign-time-server>
						Signing saves unsaved changes too, and can’t be undone. The unsigned file stays as it is.
						{certificate ? timeServerText(certificate, timeServer) : ''}
					</p>
				{/if}

				{#if error}<p class="text-danger" role="alert" data-sign-error>{error}</p>{/if}

				<div class="mt-1 flex justify-end gap-2">
					{#if creating}
						<button
							type="button"
							class="button"
							disabled={busy}
							onclick={() => {
								creating = false;
								draft = emptyCertificate();
								error = '';
							}}>Back</button
						>
						<button type="submit" class="button button-primary" disabled={!input || busy} data-certificate-save>Save certificate…</button>
					{:else}
						<button type="button" class="button" disabled={busy} onclick={close}>Cancel</button>
						<button type="submit" class="button button-primary" disabled={!ready} data-sign-save>{busy ? 'Signing…' : 'Sign and save…'}</button>
					{/if}
				</div>
			</form>
		</Dialog.Content>
	</Dialog.Portal>
</Dialog.Root>

<script module lang="ts">
	// The group shown last, shown again when Settings reopens while the app runs.
	let lastGroup = 'general';
</script>

<script lang="ts">
	// Settings (section 6.6): the groups of schema.ts as tabs down the left side under a search
	// field, the chosen group's settings at the right, a section to a card, one per row (the
	// shortcuts have a panel of their own). While something is searched for, what was found is
	// there in place of the group; picking a result goes to it.
	// Every change is stored in app data through Rust and applies at once; there is no Save
	// button. Typing in a field is stored once the typing pauses, or when the field is left.
	import { RotateCcw, Search, X } from '@lucide/svelte';
	import { getVersion } from '@tauri-apps/api/app';
	import { Dialog, Tabs } from 'bits-ui';
	import { tick, untrack } from 'svelte';

	import { toolMark } from '#lib/features/annotations/toolMark.ts';
	import { update } from '#lib/features/update/update.svelte.ts';
	import { defaultsFor } from '#lib/features/viewer/adjustments.svelte.ts';
	import { NO_ADJUSTMENTS } from '#lib/features/viewer/adjustments.ts';
	import { getSettings, resetSettings, setSettings, toAppError } from '#lib/ipc/index.ts';
	import { app } from '#lib/stores/app.svelte.ts';

	import { applySettings } from './apply.ts';
	import TrustedCertificates from '#lib/features/signatures/TrustedCertificates.svelte';
	import PagePreview from './PagePreview.svelte';
	import {
		CHECK_UPDATES_ROW,
		RESET_ADJUSTMENTS_ROW,
		RESET_COLORS_ROW,
		RESET_ROW,
		SETTING_GROUPS,
		toDraft,
		toInput,
		type Draft,
		type SettingRow as Row,
		type SettingSection
	} from './schema.ts';
	import { findSettings, type Hit } from './search.ts';
	import SearchResults from './SearchResults.svelte';
	import SettingRow from './SettingRow.svelte';
	import SettingTick from './SettingTick.svelte';
	import ShortcutsPanel from './ShortcutsPanel.svelte';

	let draft = $state<Draft | null>(null);
	let group = $state(lastGroup);
	let pending: ReturnType<typeof setTimeout> | undefined;
	/** Stores run one after another, so the last change is the one stored. */
	let stored = Promise.resolve();
	/** Changes on their way to Rust: until the last of them is back, `app.settings` is not
	 * yet what the draft says. */
	let storing = 0;
	/** A shortcut is being pressed: Esc leaves that, not the dialog. */
	let capturing = $state(false);
	let query = $state('');
	const searching = $derived(query.trim() !== '');
	const found = $derived(searching && draft ? findSettings(query, draft) : []);
	let content = $state<HTMLElement | null>(null);
	let searchField = $state<HTMLInputElement | null>(null);
	let version = $state('');

	void getVersion()
		.then((v) => (version = v))
		.catch(() => {});

	$effect(() => {
		lastGroup = group;
	});

	$effect(() => {
		if (!app.settingsOpen) {
			untrack(() => {
				if (pending !== undefined) commit();
				draft = null;
				query = '';
			});
			return;
		}
		void getSettings()
			.then((s) => (draft = toDraft(s)))
			.catch((e: unknown) => app.showError(toAppError(e)));
	});

	// The theme switched from the keyboard while the dialog is open: Appearance shows it.
	$effect(() => {
		const appearance = app.settings?.appearance;
		untrack(() => {
			if (draft && appearance && storing === 0) draft.appearance = appearance;
		});
	});

	/** Stores the draft and applies it, now or after `delay` ms without another change. */
	function commit(delay = 0) {
		clearTimeout(pending);
		pending = undefined;
		if (delay > 0) {
			pending = setTimeout(() => commit(), delay);
			return;
		}
		if (!draft) return;
		const input = toInput(draft);
		storing++;
		stored = stored.then(async () => {
			try {
				const s = await setSettings(input);
				storing--;
				applySettings(s);
			} catch (e) {
				storing--;
				app.showError(toAppError(e));
			}
		});
	}

	/** Restores the defaults, after asking: every setting, the shortcuts included. */
	async function restoreDefaults() {
		const choice = await app.ask({
			title: 'Restore default settings?',
			message: 'Every setting goes back to its default, your keyboard shortcuts and author name included.',
			detail: 'This can’t be undone.',
			buttons: [
				{ id: 'reset', label: 'Restore defaults', danger: true },
				{ id: 'cancel', label: 'Cancel' }
			],
			cancel: 'cancel'
		});
		if (choice !== 'reset') return;
		// A change still waiting to be stored is dropped with the rest.
		clearTimeout(pending);
		pending = undefined;
		stored = stored.then(async () => {
			try {
				const s = await resetSettings();
				applySettings(s);
				if (draft) draft = toDraft(s);
			} catch (e) {
				app.showError(toAppError(e));
			}
		});
	}

	/** Shows a setting the search found: its group, scrolled to it, with the focus on its
	 * control and its row tinted for a moment. */
	async function goTo(hit: Hit) {
		query = '';
		group = hit.group;
		await tick();
		const target = content?.querySelector<HTMLElement>(
			'setting' in hit.target ? `[id="setting-${hit.target.setting}"]` : `[data-command="${hit.target.command}"]`
		);
		if (!target) return;
		const row = target.closest<HTMLElement>('.setting-row, .setting-tick, .shortcut-row, .toolbar-places, .settings-section') ?? target;
		row.scrollIntoView({ block: 'center' });
		const control = target.matches('button, input') ? target : target.querySelector<HTMLElement>('[tabindex="0"], button, input');
		control?.focus({ preventScroll: true });
		row.classList.add('setting-found');
		row.addEventListener('animationend', () => row.classList.remove('setting-found'), { once: true });
	}

	/** Esc leaves the search, and closes Settings only with nothing searched for (heard on the
	 * way down, before the dialog hears it). */
	function onSearchKey(event: KeyboardEvent) {
		if (!searching) return;
		if (event.key === 'Escape') {
			event.preventDefault();
			event.stopPropagation();
			query = '';
			searchField?.focus();
		} else if (event.key === 'Enter' && event.target === searchField) {
			const first = found[0]?.hits[0];
			if (!first) return;
			event.preventDefault();
			void goTo(first);
		}
	}

	/** A section's rows as they are laid out: the tick boxes that follow one another are one
	 * grid, in columns where they have kinds. */
	type Block = { row: Row } | { ticks: { title: string; rows: Extract<Row, { kind: 'switch' }>[] }[] };
	function blocks(section: SettingSection): Block[] {
		const out: Block[] = [];
		for (const row of section.rows) {
			if (row.kind !== 'switch' || !row.tick) {
				out.push({ row });
				continue;
			}
			const last = out.at(-1);
			const ticks = last && 'ticks' in last ? last.ticks : [];
			if (ticks.length === 0) out.push({ ticks });
			const title = row.tick.column ?? '';
			const column = ticks.at(-1);
			if (column?.title === title) column.rows.push(row);
			else ticks.push({ title, rows: [row] });
		}
		return out;
	}

	/** Puts back what a section's title offers to. The button goes then, so the focus moves to
	 * the section's first control. */
	function resetSection(event: MouseEvent, id: string) {
		const section = (event.currentTarget as HTMLElement).closest('.settings-section');
		onAction(id);
		section?.querySelector<HTMLElement>('.setting-card :is(input, button)')?.focus();
	}

	function onAction(id: string) {
		if (id === RESET_ROW) void restoreDefaults();
		else if (id === CHECK_UPDATES_ROW) {
			// The update dialog waits for this one to close.
			app.settingsOpen = false;
			void update.checkNow();
		} else if (id === RESET_COLORS_ROW && draft) {
			draft.presetColors = {};
			commit();
		} else if (id === RESET_ADJUSTMENTS_ROW && draft) {
			draft.pageAdjustments = { ...NO_ADJUSTMENTS };
			commit();
		}
	}
</script>

{#snippet rowsOf(section: SettingSection, d: Draft)}
	{#each blocks(section) as block, i (i)}
		{#if 'row' in block}
			<SettingRow row={block.row} draft={d} {commit} onaction={onAction} {version} />
		{:else if block.ticks.length > 1}
			<div class="setting-columns">
				{#each block.ticks as column (column.title)}
					<div role="group" aria-label={column.title}>
						<h4 class="setting-column-title">{column.title}</h4>
						{#each column.rows as row (row.id)}<SettingTick {row} draft={d} {commit} />{/each}
					</div>
				{/each}
			</div>
		{:else}
			<div class="setting-ticks">
				{#each block.ticks[0]?.rows ?? [] as row (row.id)}<SettingTick {row} draft={d} {commit} />{/each}
			</div>
		{/if}
	{/each}
{/snippet}

<Dialog.Root bind:open={app.settingsOpen}>
	<Dialog.Portal>
		<Dialog.Overlay class="dialog-overlay" />
		<Dialog.Content
			bind:ref={content}
			class="dialog-content settings-dialog settings-window"
			escapeKeydownBehavior={capturing || searching ? 'ignore' : 'close'}
			onkeydowncapture={onSearchKey}
		>
			<Tabs.Root bind:value={group} onValueChange={() => (query = '')} orientation="vertical" class="flex min-h-0 min-w-0 flex-1">
				<div class="settings-nav">
					<Dialog.Title class="settings-title">Settings</Dialog.Title>
					<div class="settings-search">
						<Search size={14} aria-hidden="true" />
						<input
							class="field"
							bind:this={searchField}
							bind:value={query}
							id="settings-search"
							type="text"
							autocomplete="off"
							spellcheck="false"
							placeholder="Search settings"
							aria-label="Search settings"
						/>
					</div>
					<!-- The chosen group's fill is a mark that glides to the tab picked. -->
					<Tabs.List class={['tool-group flex flex-col gap-0.5', searching && 'settings-tabs-searching']} aria-label="Settings groups" {@attach toolMark}>
						<span class="tool-mark settings-mark" aria-hidden="true"></span>
						{#each SETTING_GROUPS as g (g.id)}
							<Tabs.Trigger value={g.id} class="settings-tab glide-item" onclick={() => (query = '')}>
								<g.icon size={16} aria-hidden="true" />
								<span class="truncate">{g.label}</span>
							</Tabs.Trigger>
						{/each}
					</Tabs.List>
				</div>
				{#if searching}
					<SearchResults {query} groups={found} ongo={(hit) => void goTo(hit)} />
				{:else}
					{#each SETTING_GROUPS as g (g.id)}
						<Tabs.Content value={g.id} class="settings-page">
							<h2 class="settings-heading">{g.label}</h2>
							<div class="settings-scroll">
								{#if draft}
									{@const d = draft}
									{#if g.panel?.kind === 'shortcuts'}
										<ShortcutsPanel draft={d} {commit} bind:capturing />
									{/if}
									{#each g.sections as section (section.title)}
										{@const action = section.action}
										<section class="settings-section" aria-label={section.title}>
											<div class="settings-section-head">
												<div class="min-w-0 flex-1">
													<h3 class="settings-section-title">{section.title}</h3>
													{#if section.description}
														<p class="setting-note">{section.description}</p>
													{/if}
												</div>
												{#if action}
													<button
														id="setting-{action.id}"
														type="button"
														class="section-action"
														disabled={action.disabled?.(d) ?? false}
														aria-label={action.label}
														onclick={(e) => resetSection(e, action.id)}
													>
														<RotateCcw size={12} aria-hidden="true" />
														{action.button}
													</button>
												{/if}
											</div>
											{#if section.preview}
												<div class="setting-card setting-card-preview">
													<PagePreview
														adjustments={defaultsFor(
															d.pageAdjustments,
															{ sepia: d.darkThemeSepia, invert: d.darkThemeInvert },
															d.appearance
														)}
													/>
													<div class="setting-preview-rows">{@render rowsOf(section, d)}</div>
												</div>
											{:else}
												<div class="setting-card">{@render rowsOf(section, d)}</div>
											{/if}
										</section>
									{/each}
									{#if g.panel?.kind === 'certificates'}<TrustedCertificates />{/if}
								{/if}
							</div>
						</Tabs.Content>
					{/each}
				{/if}
			</Tabs.Root>
			<Dialog.Close class="icon-button dialog-close" aria-label="Close">
				<X size={16} aria-hidden="true" />
			</Dialog.Close>
		</Dialog.Content>
	</Dialog.Portal>
</Dialog.Root>

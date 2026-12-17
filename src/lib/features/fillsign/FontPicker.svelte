<script lang="ts">
	// The font of Fill & Sign's text (section 6.15), as Word's font box: the font's name,
	// to type or to pick from a list that shows each font in itself. The standard fonts
	// every app has (written without being embedded), the fonts picked lately, then every
	// installed font text can be written in (embedded as a subset). Typing narrows the list
	// to the fonts whose names have what is typed; Enter takes the font highlighted, or the
	// one named exactly; Esc puts the name back.
	import { Check, ChevronDown } from '@lucide/svelte';
	import { Combobox } from 'bits-ui';

	import { fillSignFonts, logError } from '#lib/ipc/index.ts';

	import { STANDARD_FONTS, cssFontStack } from './fonts.ts';

	interface Props {
		/** The font shown: of the text picked, or of what is placed next; '' for several. */
		font: string;
		/** The fonts picked lately, the last first. */
		recent: readonly string[];
		disabled?: boolean;
		onfont: (font: string) => void;
	}

	let { font, recent, disabled = false, onfont }: Props = $props();

	let open = $state(false);
	let typed = $state('');
	let input = $state<HTMLInputElement | null>(null);
	let installed = $state<readonly string[]>(cached ?? []);

	$effect(() => {
		if (cached) return;
		void loadFonts().then((fonts) => (installed = fonts));
	});

	interface Group {
		key: string;
		heading: string;
		fonts: readonly string[];
	}

	const standard: readonly string[] = STANDARD_FONTS;
	const groups = $derived.by((): Group[] => {
		const query = typed.trim().toLowerCase();
		if (query && query !== font.toLowerCase()) {
			const all = [...standard, ...installed.filter((f) => !standard.includes(f))];
			return [{ key: 'found', heading: 'Fonts', fonts: all.filter((f) => f.toLowerCase().includes(query)) }];
		}
		const out: Group[] = [{ key: 'std', heading: 'Fonts in every app', fonts: standard }];
		if (recent.length) out.push({ key: 'recent', heading: 'Recently used', fonts: recent });
		out.push({ key: 'all', heading: 'All fonts', fonts: installed });
		return out;
	});
	const items = $derived(groups.flatMap((g) => g.fonts.map((f) => ({ value: `${g.key}:${f}`, label: f }))));
	/** The current font's item: in the list of all fonts where it is there. */
	const selected = $derived(
		items.find((i) => i.value === `all:${font}`)?.value ?? items.find((i) => i.label === font)?.value ?? ''
	);

	function pick(value: string) {
		const name = value.slice(value.indexOf(':') + 1);
		typed = '';
		if (name && name !== font) onfont(name);
	}

	// Closed, the box shows the font in use, whatever was typed.
	$effect(() => {
		const shown = font;
		if (!open && input && document.activeElement !== input) input.value = shown;
	});

	function onKey(event: KeyboardEvent) {
		const box = event.currentTarget as HTMLInputElement;
		if (event.key === 'Escape') {
			event.preventDefault();
			event.stopPropagation();
			open = false;
			typed = '';
			box.value = font;
			box.select();
		} else if (event.key === 'Enter') {
			// A name typed in full is taken as it is, as Word takes it.
			const named = [...standard, ...installed].find((f) => f.toLowerCase() === box.value.trim().toLowerCase());
			const highlighted = document.querySelector('[data-font-list] [data-highlighted]');
			if (named && !highlighted) {
				event.preventDefault();
				event.stopPropagation();
				open = false;
				pick(`all:${named}`);
				box.value = named;
			}
		}
	}

	function onBlur(event: FocusEvent) {
		const box = event.currentTarget as HTMLInputElement;
		if (open) return;
		typed = '';
		box.value = font;
	}
</script>

<script lang="ts" module>
	/** The installed fonts, read once a run. */
	let cached: readonly string[] | null = null;
	let loading: Promise<readonly string[]> | null = null;

	function loadFonts(): Promise<readonly string[]> {
		loading ??= fillSignFonts().then(
			(fonts) => (cached = fonts),
			(e: unknown) => {
				logError(`fill & sign fonts: ${String(e)}`);
				loading = null;
				return [];
			}
		);
		return loading;
	}
</script>

<Combobox.Root type="single" bind:open value={selected} onValueChange={pick} {items} {disabled}>
	<div class="font-box" class:font-box-disabled={disabled} data-tip="Font" data-fill-font>
		<Combobox.Input
			class="font-input"
			aria-label="Font"
			defaultValue={font}
			bind:ref={input}
			spellcheck="false"
			oninput={(event) => (typed = event.currentTarget.value)}
			onkeydown={onKey}
			onfocus={(event) => event.currentTarget.select()}
			onblur={onBlur}
		/>
		<Combobox.Trigger class="font-trigger" aria-label="Fonts" tabindex={-1}>
			<ChevronDown size={14} aria-hidden="true" />
		</Combobox.Trigger>
	</div>
	<Combobox.Portal>
		<Combobox.Content class="menu-content font-list" align="start" sideOffset={4} data-font-list>
			<Combobox.Viewport>
				{#each groups as group (group.key)}
					{#if group.fonts.length}
						<Combobox.Group>
							<Combobox.GroupHeading class="font-heading">{group.heading}</Combobox.GroupHeading>
							{#each group.fonts as name (name)}
								<Combobox.Item class="menu-item font-item" value="{group.key}:{name}" label={name}>
									<span class="w-4 shrink-0" aria-hidden="true">
										{#if name === font}<Check size={14} />{/if}
									</span>
									<span class="min-w-0 flex-1 truncate" style:font-family={cssFontStack(name)}>{name}</span>
								</Combobox.Item>
							{/each}
						</Combobox.Group>
					{/if}
				{/each}
				{#if groups.every((g) => !g.fonts.length)}
					<div class="px-3 py-2 text-fg-muted">No font has “{typed.trim()}” in its name</div>
				{/if}
			</Combobox.Viewport>
		</Combobox.Content>
	</Combobox.Portal>
</Combobox.Root>

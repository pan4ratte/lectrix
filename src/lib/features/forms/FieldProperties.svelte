<script lang="ts">
	// The properties of the fields picked in Prepare form (section 6.15), under the Fields
	// pane's list: General (name, tooltip, visibility, orientation, read only, required),
	// Appearance (border, fill, font, text colour), the options of the kind of field, its
	// format, check and calculation (text fields and dropdowns, ADR 0041), and what a click on
	// it does. They show the first field picked; a change applies to every field picked at
	// once, as one undo step: text when its box is left (or with Enter), the rest as it is
	// picked. The name is shown for one field alone, the options for fields of one kind.
	import { untrack } from 'svelte';

	import Dropdown from '#lib/components/Dropdown.svelte';
	import ColorPicker from '#lib/features/annotations/ColorPicker.svelte';
	import type {
		BorderStyle,
		ButtonHighlight,
		CalcOp,
		CheckStyle,
		ChoiceOption,
		DesignWidget,
		FieldAction,
		FieldCalculation,
		FieldEditInput,
		FieldFormat,
		FieldValidation,
		TextAlign,
		Visibility
	} from '#lib/ipc/index.ts';
	import type { DocTab } from '#lib/stores/doc.svelte.ts';

	import type { PrepareState } from './prepare.svelte.ts';
	import {
		CALC_OPS,
		CURRENCIES,
		CURRENCY_PLACES,
		DATE_FORMATS,
		SEPARATORS,
		SPECIALS,
		TIME_FORMATS,
		formatExample,
		kindLabel,
		moveItem,
		newFormat,
		newKindOf,
		notationName,
		typedNumber,
		wholeNumber,
		widgetKey
	} from './prepare.ts';

	let { tab, prepare }: { tab: DocTab; prepare: PrepareState } = $props();

	const widgets = $derived(prepare.selection);
	const w = $derived(widgets[0] ?? null);
	const p = $derived(w?.props ?? null);
	/** The kind the fields picked share, or null for fields of several kinds. */
	const kind = $derived.by(() => {
		const kinds = new Set(widgets.map(newKindOf));
		return kinds.size === 1 ? [...kinds][0]! : null;
	});
	const oneField = $derived(prepare.selectedFields.size === 1);
	const editable = $derived(prepare.editable && !(w?.signed ?? false));
	const hasText = $derived(kind !== null && kind !== 'checkbox' && kind !== 'radio' && kind !== 'signature');

	const VISIBILITY: { value: Visibility; label: string }[] = [
		{ value: 'visible', label: 'Visible' },
		{ value: 'hidden', label: 'Hidden' },
		{ value: 'noPrint', label: 'Visible but doesn’t print' },
		{ value: 'hiddenPrintable', label: 'Hidden but printable' }
	];
	const ORIENTATIONS = [0, 90, 180, 270].map((value) => ({ value, label: `${value}°` }));
	const BORDER_WIDTHS = [
		{ value: 1, label: 'Thin' },
		{ value: 2, label: 'Medium' },
		{ value: 3, label: 'Thick' }
	];
	const BORDER_STYLES: { value: BorderStyle; label: string }[] = [
		{ value: 'solid', label: 'Solid' },
		{ value: 'dashed', label: 'Dashed' },
		{ value: 'beveled', label: 'Beveled' },
		{ value: 'inset', label: 'Inset' },
		{ value: 'underline', label: 'Underline' }
	];
	const ALIGNS: { value: TextAlign; label: string }[] = [
		{ value: 'left', label: 'Left' },
		{ value: 'center', label: 'Center' },
		{ value: 'right', label: 'Right' }
	];
	const CHECK_STYLES: { value: CheckStyle; label: string }[] = [
		{ value: 'check', label: 'Check' },
		{ value: 'circle', label: 'Circle' },
		{ value: 'cross', label: 'Cross' },
		{ value: 'diamond', label: 'Diamond' },
		{ value: 'square', label: 'Square' },
		{ value: 'star', label: 'Star' }
	];
	const HIGHLIGHTS: { value: ButtonHighlight; label: string }[] = [
		{ value: 'none', label: 'None' },
		{ value: 'invert', label: 'Invert' },
		{ value: 'outline', label: 'Outline' },
		{ value: 'push', label: 'Push' }
	];
	const SIZES = [0, 6, 7, 8, 9, 10, 11, 12, 14, 16, 18, 20, 24, 28, 36, 48, 72];
	const sizes = $derived(
		[...new Set([...SIZES, p?.fontSize ?? 0])].sort((a, b) => a - b).map((value) => ({ value, label: value === 0 ? 'Auto' : `${value} pt` }))
	);
	const fonts = $derived.by(() => {
		const list = (prepare.design?.fonts ?? []).map((f) => ({ value: f.resource, label: f.name }));
		if (p && !list.some((f) => f.value === p.font)) list.push({ value: p.font, label: p.font });
		return list;
	});
	// ----- format, check, calculation -----

	/** The kinds of field that have a format, a check and a calculation, as in Acrobat. */
	const formatted = $derived(kind === 'text' || kind === 'date' || kind === 'combo');
	const FORMAT_KINDS: { value: FieldFormat['kind']; label: string }[] = [
		{ value: 'none', label: 'None' },
		{ value: 'number', label: 'Number' },
		{ value: 'percent', label: 'Percentage' },
		{ value: 'date', label: 'Date' },
		{ value: 'time', label: 'Time' },
		{ value: 'special', label: 'Special' },
		{ value: 'custom', label: 'Custom script' }
	];
	const DECIMALS = Array.from({ length: 11 }, (_, value) => ({ value, label: String(value) }));
	/** The value of the Format list's item that has a format typed in (no format is empty). */
	const CUSTOM = '';
	const VALIDATIONS: { value: FieldValidation['kind']; label: string }[] = [
		{ value: 'none', label: 'Not checked' },
		{ value: 'range', label: 'In a range' },
		{ value: 'custom', label: 'Custom script' }
	];
	type CalcChoice = CalcOp | Exclude<FieldCalculation['kind'], 'simple'>;
	const CALCULATIONS: { value: CalcChoice; label: string }[] = [
		{ value: 'none', label: 'Not calculated' },
		...CALC_OPS,
		{ value: 'notation', label: 'A formula of fields' },
		{ value: 'custom', label: 'Custom script' }
	];
	/** The date or time format is typed in rather than picked (it is none of the list's, or
	 * Custom was picked). */
	let typingFormat = $state(false);
	const example = $derived(p ? formatExample(p.format, new Date(2026, 10, 5, 14, 30, 15)) : null);
	/** The names a calculation can be made of: every field's but the fields picked. */
	const calcNames = $derived.by(() => {
		const own = new Set(widgets.map((g) => g.name));
		return fieldNames.filter((n) => !own.has(n));
	});
	/** A field's place in the calculation order, 1-based, or 0. */
	const calcPlace = $derived(w ? prepare.calcOrder.findIndex((g) => g.field === w.field) + 1 : 0);

	// A custom script, or a formula, picked shows its box before anything is written (an
	// empty one would be no script at all); the field keeps what it had until it is typed in.
	let pendingFormat = $state(false);
	let pendingValidation = $state(false);
	let pendingCalc = $state<'notation' | 'custom' | null>(null);

	function setFormat(format: FieldFormat) {
		set({ kind: 'format', value: format });
	}

	function pickFormat(kind: FieldFormat['kind']) {
		typingFormat = false;
		pendingFormat = kind === 'custom';
		if (!pendingFormat) setFormat(newFormat(kind));
	}

	function pickValidation(kind: FieldValidation['kind']) {
		pendingValidation = kind === 'custom';
		if (kind === 'none') set({ kind: 'validation', value: { kind: 'none' } });
		else if (kind === 'range') set({ kind: 'validation', value: { kind: 'range', min: null, max: null } });
	}

	function calcChoice(c: FieldCalculation): CalcChoice {
		return c.kind === 'simple' ? c.op : c.kind;
	}

	function pickCalculation(choice: CalcChoice, now: FieldCalculation) {
		pendingCalc = null;
		if (choice === 'none') {
			set({ kind: 'calculation', value: { kind: 'none' } });
		} else if (choice === 'notation') {
			// A sum or the like becomes the same formula; else the formula is typed first.
			if (now.kind === 'simple' && now.fields.length && now.op !== 'min' && now.op !== 'max' && now.op !== 'average') {
				const sign = now.op === 'product' ? ' * ' : ' + ';
				set({ kind: 'calculation', value: { kind: 'notation', notation: now.fields.map(notationName).join(sign) } });
			} else {
				pendingCalc = 'notation';
			}
		} else if (choice === 'custom') {
			pendingCalc = 'custom';
		} else {
			set({ kind: 'calculation', value: { kind: 'simple', op: choice, fields: now.kind === 'simple' ? now.fields : [] } });
		}
	}

	/** A bound of a range typed in its box: sent, or the box put back if it isn't a number. */
	function setBound(box: HTMLInputElement, v: Extract<FieldValidation, { kind: 'range' }>, which: 'min' | 'max') {
		const n = typedNumber(box.value);
		if (Number.isNaN(n)) {
			box.value = v[which] === null ? '' : String(v[which]);
			return;
		}
		set({ kind: 'validation', value: { ...v, [which]: n } });
	}

	type ActionKind = FieldAction['kind'];
	const ACTIONS: { value: ActionKind; label: string }[] = [
		{ value: 'none', label: 'None' },
		{ value: 'goToPage', label: 'Go to a page' },
		{ value: 'openLink', label: 'Open a web link' },
		{ value: 'resetForm', label: 'Clear the form' },
		{ value: 'showHide', label: 'Show or hide fields' },
		{ value: 'javaScript', label: 'Run a script' }
	];
	const actions = $derived(p?.action.kind === 'other' ? [...ACTIONS, { value: 'other' as const, label: 'Another action' }] : ACTIONS);
	/** The names of the form's fields, for an action that names some. */
	const fieldNames = $derived([...new Set(prepare.widgets.map((g) => g.name))].sort((a, b) => a.localeCompare(b, undefined, { numeric: true })));

	function set(...edits: FieldEditInput[]) {
		void prepare.setProps(edits);
	}

	/** Enter leaves a one-line box, which sends its text. */
	function enterSends(event: KeyboardEvent) {
		if (event.key === 'Enter') {
			event.preventDefault();
			(event.currentTarget as HTMLInputElement).blur();
		}
	}

	function newAction(kind: ActionKind): FieldAction {
		switch (kind) {
			case 'goToPage':
				return { kind, page: tab.currentPage };
			case 'openLink':
				return { kind, url: 'https://' };
			case 'resetForm':
				return { kind, fields: [] };
			case 'showHide':
				return { kind, fields: [], hide: false };
			case 'javaScript':
				return { kind, code: '' };
			default:
				return { kind: 'none' };
		}
	}

	function toggleName(list: readonly string[], name: string, on: boolean): string[] {
		return on ? [...list, name] : list.filter((n) => n !== name);
	}

	// ----- a dropdown's or list's items -----

	/** The item picked in the list of items. */
	let item = $state(0);
	let newLabel = $state('');
	let newValue = $state('');

	const wKey = $derived(w ? widgetKey(w) : '');
	$effect(() => {
		void wKey;
		untrack(() => {
			item = 0;
			newLabel = '';
			newValue = '';
			typingFormat = false;
			pendingFormat = false;
			pendingValidation = false;
			pendingCalc = null;
		});
	});

	function setOptions(options: ChoiceOption[], defaults?: string[]) {
		const edits: FieldEditInput[] = [{ kind: 'options', value: options }];
		if (defaults) edits.push({ kind: 'defaultChoice', value: defaults });
		set(...edits);
	}

	function addItem(options: readonly ChoiceOption[]) {
		const label = newLabel.trim();
		if (!label) return;
		const value = newValue.trim() || label;
		if (options.some((o) => o.value === value)) return;
		setOptions([...options, { value, label }]);
		item = options.length;
		newLabel = '';
		newValue = '';
	}

	function removeItem(options: readonly ChoiceOption[], defaults: readonly string[]) {
		const gone = options[item];
		if (!gone) return;
		setOptions(
			options.filter((_, i) => i !== item),
			defaults.filter((d) => d !== gone.value)
		);
		item = Math.max(0, item - 1);
	}

	function moveOption(options: readonly ChoiceOption[], step: -1 | 1) {
		const o = options[item];
		if (!o) return;
		setOptions(moveItem(options, o, step));
		item = Math.max(0, Math.min(options.length - 1, item + step));
	}

	function toggleDefault(value: string, multi: boolean, defaults: readonly string[]) {
		const on = defaults.includes(value);
		set({ kind: 'defaultChoice', value: on ? defaults.filter((d) => d !== value) : multi ? [...defaults, value] : [value] });
	}

	// ----- focus -----

	let nameBox: HTMLInputElement | undefined = $state();
	let seenFocus = untrack(() => prepare.propertiesFocus);
	$effect(() => {
		const n = prepare.propertiesFocus;
		if (n === seenFocus) return;
		seenFocus = n;
		const box = untrack(() => nameBox);
		box?.focus();
		box?.select();
	});
</script>

{#snippet heading(text: string)}
	<h3 class="mt-2 text-xs font-semibold tracking-wide text-fg-muted uppercase">{text}</h3>
{/snippet}

{#snippet check(label: string, checked: boolean, onchange: (on: boolean) => void, disabled = false)}
	<label class="flex items-center gap-2 text-sm">
		<input type="checkbox" {checked} disabled={!editable || disabled} onchange={(e) => onchange(e.currentTarget.checked)} />
		{label}
	</label>
{/snippet}

{#snippet colour(label: string, value: string | null, oncolor: (c: string | null) => void, none: boolean)}
	<div class="prop-row">
		<span class="prop-label">{label}</span>
		<div class="flex items-center gap-2">
			{#if editable}
				<ColorPicker color={value} opacity={null} {label} oncolor={(c) => oncolor(c)} />
			{:else}
				<span class="swatch-dot" style:--swatch={value ?? 'transparent'} aria-hidden="true"></span>
			{/if}
			{#if none && value !== null}
				<button type="button" class="button h-[26px]" disabled={!editable} onclick={() => oncolor(null)}>None</button>
			{:else if none}
				<span class="text-sm text-fg-muted">None</span>
			{/if}
		</div>
	</div>
{/snippet}

{#snippet code(label: string, value: string, onchange: (code: string) => void)}
	<label class="flex flex-col gap-1 text-sm">
		<span>{label}</span>
		{#key value}
			<textarea
				class="field min-h-[72px] p-2 font-mono text-xs"
				{value}
				spellcheck="false"
				disabled={!editable}
				onchange={(e) => onchange(e.currentTarget.value)}
			></textarea>
		{/key}
	</label>
{/snippet}

{#snippet names(list: readonly string[], onchange: (list: string[]) => void, allLabel: string, choices: readonly string[] = fieldNames)}
	<div class="flex max-h-[140px] flex-col gap-1 overflow-x-hidden overflow-y-auto rounded-control border border-line p-2" role="group" aria-label="Fields">
		<span class="text-xs text-fg-muted">{list.length === 0 ? allLabel : `${list.length} picked`}</span>
		{#each choices as name (name)}
			<label class="flex items-center gap-2 text-sm">
				<input type="checkbox" checked={list.includes(name)} disabled={!editable} onchange={(e) => onchange(toggleName(list, name, e.currentTarget.checked))} />
				<span class="truncate">{name}</span>
			</label>
		{/each}
	</div>
{/snippet}

<div class="flex flex-col gap-2 p-3" data-field-properties>
	{#if !w || !p}
		<p class="text-sm text-fg-muted">Pick a field to see its properties, or a field tool in the bar to add one.</p>
	{:else}
		<p class="text-sm font-semibold">
			{#if widgets.length === 1}{kindLabel(w)}{:else}{widgets.length} fields{#if kind}, {kindLabel(w).toLowerCase()}s{/if}{/if}
		</p>
		{#if w.signed}
			<p class="text-sm text-fg-muted" role="note">This field is signed: it can be moved, but not changed.</p>
		{/if}

		{@render heading('General')}
		{#if oneField}
			<label class="prop-row">
				<span class="prop-label">{w.kind === 'radio' ? 'Group name' : 'Name'}</span>
				{#key w.name}
					<input
						class="field h-7 min-w-0 flex-1"
						value={w.name}
						disabled={!editable}
						spellcheck="false"
						bind:this={nameBox}
						onchange={(e) => {
							const name = e.currentTarget.value.trim();
							if (name && name !== w.name) set({ kind: 'name', value: name });
							else e.currentTarget.value = w.name;
						}}
						onkeydown={enterSends}
						data-prop="name"
					/>
				{/key}
			</label>
			{#if w.widgets > 1}
				<p class="text-xs text-fg-muted">
					{w.kind === 'radio' ? `${w.widgets} buttons in this group` : `On ${w.widgets} places: they show the same value`}
				</p>
			{/if}
		{/if}
		<label class="prop-row">
			<span class="prop-label">Tooltip</span>
			{#key p.tooltip}
				<input
					class="field h-7 min-w-0 flex-1"
					value={p.tooltip}
					disabled={!editable}
					onchange={(e) => set({ kind: 'tooltip', value: e.currentTarget.value })}
					onkeydown={enterSends}
				/>
			{/key}
		</label>
		<div class="prop-row">
			<span class="prop-label">Shown</span>
			<Dropdown class="h-7 flex-1" label="Shown" value={p.visibility} options={VISIBILITY} disabled={!editable} onchange={(v) => set({ kind: 'visibility', value: v })} />
		</div>
		<div class="prop-row">
			<span class="prop-label">Orientation</span>
			<Dropdown class="h-7 flex-1" label="Orientation" value={p.orientation} options={ORIENTATIONS} disabled={!editable} onchange={(v) => set({ kind: 'orientation', value: v })} />
		</div>
		<div class="flex flex-wrap gap-x-4 gap-y-1">
			{@render check('Read only', p.readOnly, (on) => set({ kind: 'readOnly', value: on }))}
			{#if kind !== 'button'}
				{@render check('Required', p.required, (on) => set({ kind: 'required', value: on }))}
			{/if}
		</div>

		{@render heading('Appearance')}
		{@render colour('Border', p.borderColor, (c) => set({ kind: 'borderColor', value: c }), true)}
		{#if p.borderColor !== null}
			<div class="prop-row">
				<span class="prop-label">Line</span>
				<div class="flex flex-1 gap-2">
					<Dropdown class="h-7 flex-1" label="Line thickness" value={p.borderWidth} options={BORDER_WIDTHS} disabled={!editable} onchange={(v) => set({ kind: 'borderWidth', value: v })} />
					<Dropdown class="h-7 flex-1" label="Line style" value={p.borderStyle} options={BORDER_STYLES} disabled={!editable} onchange={(v) => set({ kind: 'borderStyle', value: v })} />
				</div>
			</div>
		{/if}
		{@render colour('Fill', p.fillColor, (c) => set({ kind: 'fillColor', value: c }), true)}
		{#if kind !== 'signature'}
			{#if hasText}
				<div class="prop-row">
					<span class="prop-label">Font</span>
					<Dropdown class="h-7 flex-1" label="Font" value={p.font} options={fonts} disabled={!editable} onchange={(v) => set({ kind: 'font', value: v })} />
				</div>
			{/if}
			<div class="prop-row">
				<span class="prop-label">Size</span>
				<Dropdown class="h-7 flex-1" label="Font size" value={p.fontSize} options={sizes} disabled={!editable} onchange={(v) => set({ kind: 'fontSize', value: v })} />
			</div>
			{@render colour(kind === 'checkbox' || kind === 'radio' ? 'Mark' : 'Text', p.textColor, (c) => c && set({ kind: 'textColor', value: c }), false)}
		{/if}

		{#if kind === 'text' || kind === 'date'}
			{@render heading('Options')}
			<div class="prop-row">
				<span class="prop-label">Align</span>
				<Dropdown class="h-7 flex-1" label="Alignment" value={p.align} options={ALIGNS} disabled={!editable} onchange={(v) => set({ kind: 'align', value: v })} />
			</div>
			<label class="prop-row">
				<span class="prop-label">Default</span>
				{#key p.defaultText}
					<input
						class="field h-7 min-w-0 flex-1"
						value={p.defaultText}
						disabled={!editable}
						onchange={(e) => set({ kind: 'defaultText', value: e.currentTarget.value })}
						onkeydown={enterSends}
					/>
				{/key}
			</label>
			{#if kind === 'text'}
				<div class="flex flex-col gap-1">
					{@render check('Several lines', p.multiline, (on) => set({ kind: 'multiline', value: on }), p.comb)}
					{@render check('Scroll long text', p.scrolls, (on) => set({ kind: 'scrolls', value: on }), p.comb)}
					{@render check('Check spelling', p.spellCheck, (on) => set({ kind: 'spellCheck', value: on }))}
					{@render check('Password', p.password, (on) => set({ kind: 'password', value: on }), p.multiline || p.comb)}
					<div class="flex items-center gap-2">
						{@render check('At most', p.maxLen !== null, (on) => set({ kind: 'maxLen', value: on ? Math.max(1, p.defaultText.length || 10) : null }), p.comb)}
						{#if p.maxLen !== null}
							{#key p.maxLen}
								<input
									class="field h-7 w-16 tabular-nums"
									value={p.maxLen}
									inputmode="numeric"
									aria-label="Most characters"
									disabled={!editable}
									onchange={(e) => {
										const n = wholeNumber(e.currentTarget.value, 1);
										if (n !== null) set({ kind: 'maxLen', value: n });
										else e.currentTarget.value = String(p.maxLen);
									}}
									onkeydown={enterSends}
								/>
							{/key}
							<span class="text-sm">characters</span>
						{/if}
					</div>
					{@render check(
						'A box for each character',
						p.comb,
						(on) => set({ kind: 'comb', value: on }),
						p.maxLen === null || p.multiline || p.password || p.scrolls
					)}
				</div>
			{/if}
		{:else if kind === 'checkbox' || kind === 'radio'}
			{@render heading('Options')}
			<div class="prop-row">
				<span class="prop-label">Mark</span>
				<Dropdown class="h-7 flex-1" label="Mark style" value={p.checkStyle} options={CHECK_STYLES} disabled={!editable} onchange={(v) => set({ kind: 'checkStyle', value: v })} />
			</div>
			{#if widgets.length === 1}
				<label class="prop-row">
					<span class="prop-label">Value</span>
					{#key p.exportValue}
						<input
							class="field h-7 min-w-0 flex-1"
							value={p.exportValue}
							disabled={!editable}
							spellcheck="false"
							onchange={(e) => {
								const v = e.currentTarget.value.trim();
								if (v && v !== 'Off' && v !== p.exportValue) set({ kind: 'exportValue', value: v });
								else e.currentTarget.value = p.exportValue;
							}}
							onkeydown={enterSends}
							data-tip="What the form holds when this is checked"
						/>
					{/key}
				</label>
			{/if}
			{@render check('Checked by default', p.checkedByDefault, (on) => set({ kind: 'checkedByDefault', value: on }), widgets.length > 1 && kind === 'radio')}
		{:else if kind === 'combo' || kind === 'list'}
			{@const options = p.options}
			{@const defaults = p.defaultChoice}
			{@const multi = kind === 'list' && p.multiSelect}
			{@render heading('Items')}
			<div class="flex flex-col gap-1">
				<div class="flex max-h-[160px] flex-col overflow-x-hidden overflow-y-auto rounded-control border border-line" role="listbox" aria-label="Items" tabindex="-1">
					{#each options as o, i (o.value)}
						<div
							class="fields-row"
							role="option"
							aria-selected={i === item}
							tabindex="-1"
							onclick={() => (item = i)}
							onkeydown={() => {}}
						>
							<input
								type="checkbox"
								checked={defaults.includes(o.value)}
								disabled={!editable}
								aria-label="Chosen by default"
								data-tip="Chosen by default"
								onchange={() => toggleDefault(o.value, multi, defaults)}
							/>
							<span class="min-w-0 flex-1 truncate">{o.label}</span>
							{#if o.value !== o.label}<span class="truncate text-xs text-fg-muted">{o.value}</span>{/if}
						</div>
					{:else}
						<p class="px-2 py-1 text-sm text-fg-muted">No items yet.</p>
					{/each}
				</div>
				<div class="flex gap-1">
					<button type="button" class="button h-[26px]" disabled={!editable || !options[item]} onclick={() => removeItem(options, defaults)}>Delete</button>
					<button type="button" class="button h-[26px]" disabled={!editable || item === 0 || p.sort} onclick={() => moveOption(options, -1)}>Up</button>
					<button type="button" class="button h-[26px]" disabled={!editable || item >= options.length - 1 || p.sort} onclick={() => moveOption(options, 1)}>Down</button>
				</div>
				<form
					class="flex flex-col gap-1"
					onsubmit={(e) => {
						e.preventDefault();
						addItem(options);
					}}
				>
					<input class="field h-7" placeholder="Item" aria-label="New item" bind:value={newLabel} disabled={!editable} />
					<div class="flex gap-1">
						<input class="field h-7 min-w-0 flex-1" placeholder="Value (the item, if empty)" aria-label="New item’s value" bind:value={newValue} disabled={!editable} />
						<button type="submit" class="button h-7" disabled={!editable || !newLabel.trim()}>Add</button>
					</div>
				</form>
			</div>
			{@render heading('Options')}
			<div class="flex flex-col gap-1">
				{@render check('Sort items', p.sort, (on) => set({ kind: 'sort', value: on }))}
				{#if kind === 'combo'}
					{@render check('Allow typing other text', p.editable, (on) => set({ kind: 'editable', value: on }))}
					{#if p.editable}
						{@render check('Check spelling', p.spellCheck, (on) => set({ kind: 'spellCheck', value: on }))}
					{/if}
				{:else}
					{@render check('Allow picking several', p.multiSelect, (on) => set({ kind: 'multiSelect', value: on }))}
				{/if}
				{@render check('Keep the choice at once', p.commitOnChange, (on) => set({ kind: 'commitOnChange', value: on }), multi)}
			</div>
		{:else if kind === 'button'}
			{@render heading('Options')}
			<label class="prop-row">
				<span class="prop-label">Label</span>
				{#key p.caption}
					<input
						class="field h-7 min-w-0 flex-1"
						value={p.caption}
						disabled={!editable}
						onchange={(e) => set({ kind: 'caption', value: e.currentTarget.value })}
						onkeydown={enterSends}
					/>
				{/key}
			</label>
			<div class="prop-row">
				<span class="prop-label">Pressed</span>
				<Dropdown class="h-7 flex-1" label="Look while pressed" value={p.highlight} options={HIGHLIGHTS} disabled={!editable} onchange={(v) => set({ kind: 'highlight', value: v })} />
			</div>
		{/if}

		{#if formatted}
			{@const format = p.format}
			{@const formatKind = pendingFormat ? 'custom' : format.kind}
			{@render heading('Format')}
			<Dropdown class="h-7" label="Format" value={formatKind} options={FORMAT_KINDS} disabled={!editable} onchange={pickFormat} />
			{#if format.kind === 'number' || format.kind === 'percent'}
				{#if !pendingFormat}
					<div class="prop-row">
						<span class="prop-label">Decimals</span>
						<Dropdown class="h-7 flex-1" label="Decimal places" value={format.decimals} options={DECIMALS} disabled={!editable} onchange={(v) => setFormat({ ...format, decimals: v })} />
					</div>
					<div class="prop-row">
						<span class="prop-label">Separators</span>
						<Dropdown class="h-7 flex-1" label="Separators" value={format.separator} options={SEPARATORS} disabled={!editable} onchange={(v) => setFormat({ ...format, separator: v })} />
					</div>
				{/if}
			{/if}
			{#if pendingFormat || format.kind === 'custom'}
				{@const scripts = format.kind === 'custom' ? format : { format: '', keystroke: '' }}
				{@render code('Format script', scripts.format, (v) => setFormat({ kind: 'custom', format: v, keystroke: scripts.keystroke }))}
				{@render code('Keystroke script', scripts.keystroke, (v) => setFormat({ kind: 'custom', format: scripts.format, keystroke: v }))}
			{:else if format.kind === 'number'}
				{@const currencies = CURRENCIES.some((c) => c.value === format.currency) ? CURRENCIES : [...CURRENCIES, { value: format.currency, label: format.currency }]}
				<div class="prop-row">
					<span class="prop-label">Currency</span>
					<Dropdown class="h-7 flex-1" label="Currency" value={format.currency} options={currencies} disabled={!editable} onchange={(v) => setFormat({ ...format, currency: v })} />
				</div>
				{#if format.currency}
					<div class="prop-row">
						<span class="prop-label">Symbol</span>
						<Dropdown class="h-7 flex-1" label="Where the currency symbol goes" value={format.currencyPlace} options={CURRENCY_PLACES} disabled={!editable} onchange={(v) => setFormat({ ...format, currencyPlace: v })} />
					</div>
				{/if}
				<div class="flex flex-wrap gap-x-4 gap-y-1">
					{@render check('Negative in brackets', format.parentheses, (on) => setFormat({ ...format, parentheses: on }))}
					{@render check('Negative in red', format.red, (on) => setFormat({ ...format, red: on }))}
				</div>
			{:else if format.kind === 'date' || format.kind === 'time'}
				{@const list = format.kind === 'date' ? DATE_FORMATS : TIME_FORMATS}
				{@const typed = typingFormat || !list.includes(format.format)}
				<div class="prop-row">
					<span class="prop-label">{format.kind === 'date' ? 'Date' : 'Time'}</span>
					<Dropdown
						class="h-7 flex-1"
						label={format.kind === 'date' ? 'Date format' : 'Time format'}
						value={typed ? CUSTOM : format.format}
						options={[...list.map((value) => ({ value, label: value })), { value: CUSTOM, label: 'Custom' }]}
						disabled={!editable}
						onchange={(v) => {
							typingFormat = v === CUSTOM;
							if (v !== CUSTOM) setFormat({ ...format, format: v });
						}}
					/>
				</div>
				{#if typed}
					<label class="prop-row">
						<span class="prop-label">Custom</span>
						{#key format.format}
							<input
								class="field h-7 min-w-0 flex-1 font-mono"
								value={format.format}
								aria-label={format.kind === 'date' ? 'Custom date format' : 'Custom time format'}
								disabled={!editable}
								spellcheck="false"
								onchange={(e) => {
									const v = e.currentTarget.value.trim();
									if (v) setFormat({ ...format, format: v });
									else e.currentTarget.value = format.format;
								}}
								onkeydown={enterSends}
							/>
						{/key}
					</label>
					<p class="text-xs text-fg-muted">
						{format.kind === 'date'
							? 'd or dd for the day, m, mm, mmm or mmmm for the month, yy or yyyy for the year; HH:MM adds the time.'
							: 'h or hh for 12 hours, H or HH for 24, MM for minutes, ss for seconds, tt for am or pm.'}
					</p>
				{/if}
			{:else if format.kind === 'special'}
				<div class="prop-row">
					<span class="prop-label">Type</span>
					<Dropdown class="h-7 flex-1" label="Special format" value={format.special} options={SPECIALS} disabled={!editable} onchange={(v) => setFormat({ ...format, special: v })} />
				</div>
				{#if format.special === 'mask'}
					<label class="prop-row">
						<span class="prop-label">Mask</span>
						{#key format.mask}
							<input
								class="field h-7 min-w-0 flex-1 font-mono"
								value={format.mask}
								placeholder="999-AAA"
								aria-label="Mask"
								disabled={!editable}
								spellcheck="false"
								onchange={(e) => setFormat({ ...format, mask: e.currentTarget.value })}
								onkeydown={enterSends}
							/>
						{/key}
					</label>
					<p class="text-xs text-fg-muted">9 a digit, A a letter, O a letter or a digit, X any character; anything else is put in as it stands.</p>
				{/if}
			{/if}
			{#if example && !pendingFormat}
				<p class="text-xs text-fg-muted">Example: <span class={example.red ? 'text-danger' : 'text-fg'}>{example.text}</span></p>
			{/if}

			{@const validation = p.validation}
			{@const validationKind = pendingValidation ? 'custom' : validation.kind}
			{@render heading('Validate')}
			<Dropdown class="h-7" label="Check the value" value={validationKind} options={VALIDATIONS} disabled={!editable} onchange={pickValidation} />
			{#if validationKind === 'custom'}
				{@render code('Validation script', validation.kind === 'custom' ? validation.code : '', (v) => set({ kind: 'validation', value: { kind: 'custom', code: v } }))}
			{:else if validation.kind === 'range'}
				<div class="prop-row">
					<span class="prop-label">From</span>
					{#key validation.min}
						<input
							class="field h-7 w-20 tabular-nums"
							value={validation.min ?? ''}
							inputmode="decimal"
							placeholder="Any"
							aria-label="Smallest value"
							disabled={!editable}
							onchange={(e) => setBound(e.currentTarget, validation, 'min')}
							onkeydown={enterSends}
						/>
					{/key}
					<span class="text-sm">to</span>
					{#key validation.max}
						<input
							class="field h-7 w-20 tabular-nums"
							value={validation.max ?? ''}
							inputmode="decimal"
							placeholder="Any"
							aria-label="Largest value"
							disabled={!editable}
							onchange={(e) => setBound(e.currentTarget, validation, 'max')}
							onkeydown={enterSends}
						/>
					{/key}
				</div>
			{/if}

			{@const calc = p.calculation}
			{@const choice = pendingCalc ?? calcChoice(calc)}
			{@render heading('Calculate')}
			<Dropdown class="h-7" label="Calculate the value" value={choice} options={CALCULATIONS} disabled={!editable} onchange={(v) => pickCalculation(v, calc)} />
			{#if choice === 'notation'}
				{#key calc}
					<input
						class="field h-7 font-mono text-xs"
						value={calc.kind === 'notation' ? calc.notation : ''}
						placeholder="Price * Quantity"
						aria-label="Formula"
						disabled={!editable}
						spellcheck="false"
						onchange={(e) => {
							const v = e.currentTarget.value.trim();
							if (v) set({ kind: 'calculation', value: { kind: 'notation', notation: v } });
						}}
						onkeydown={enterSends}
					/>
				{/key}
				<p class="text-xs text-fg-muted">Field names with + − * / and brackets between them, as in Acrobat. A backslash goes before a space or a sign in a name: Unit\ Price.</p>
			{:else if choice === 'custom'}
				{@render code('Calculation script', calc.kind === 'custom' ? calc.code : '', (v) => set({ kind: 'calculation', value: { kind: 'custom', code: v } }))}
			{:else if calc.kind === 'simple'}
				{@render names(calc.fields, (fields) => set({ kind: 'calculation', value: { ...calc, fields } }), 'No field picked', [...new Set([...calcNames, ...calc.fields])])}
			{/if}
			{#if calcPlace > 0}
				<button type="button" class="button h-[26px] self-start" onclick={() => (prepare.sort = 'calc')}>
					Calculation order: {calcPlace} of {prepare.calcOrder.length}
				</button>
			{/if}
		{/if}

		{#if kind !== null && kind !== 'signature'}
			{@const action = p.action}
			{@render heading('When clicked')}
			<Dropdown
				class="h-7"
				label="When clicked"
				value={action.kind}
				options={actions}
				disabled={!editable}
				onchange={(v) => set({ kind: 'action', value: newAction(v) })}
			/>
			{#if action.kind === 'goToPage'}
				<label class="prop-row">
					<span class="prop-label">Page</span>
					{#key action.page}
						<input
							class="field h-7 w-20 tabular-nums"
							value={action.page + 1}
							inputmode="numeric"
							disabled={!editable}
							onchange={(e) => {
								const n = wholeNumber(e.currentTarget.value, 1);
								if (n !== null && n <= tab.pageCount) set({ kind: 'action', value: { kind: 'goToPage', page: n - 1 } });
								else e.currentTarget.value = String(action.page + 1);
							}}
							onkeydown={enterSends}
						/>
					{/key}
					<span class="text-sm text-fg-muted">of {tab.pageCount}</span>
				</label>
			{:else if action.kind === 'openLink'}
				{#key action.url}
					<input
						class="field h-7"
						value={action.url}
						aria-label="Web address"
						disabled={!editable}
						spellcheck="false"
						onchange={(e) => set({ kind: 'action', value: { kind: 'openLink', url: e.currentTarget.value.trim() } })}
						onkeydown={enterSends}
					/>
				{/key}
			{:else if action.kind === 'resetForm'}
				{@render names(action.fields, (fields) => set({ kind: 'action', value: { kind: 'resetForm', fields } }), 'Every field')}
			{:else if action.kind === 'showHide'}
				<Dropdown
					class="h-7"
					label="Show or hide"
					value={action.hide ? 'hide' : 'show'}
					options={[
						{ value: 'show', label: 'Show these fields' },
						{ value: 'hide', label: 'Hide these fields' }
					]}
					disabled={!editable}
					onchange={(v) => set({ kind: 'action', value: { ...action, hide: v === 'hide' } })}
				/>
				{@render names(action.fields, (fields) => set({ kind: 'action', value: { ...action, fields } }), 'No field picked')}
			{:else if action.kind === 'javaScript'}
				{#key action.code}
					<textarea
						class="field min-h-[96px] p-2 font-mono text-xs"
						value={action.code}
						aria-label="Script"
						spellcheck="false"
						disabled={!editable}
						onchange={(e) => set({ kind: 'action', value: { kind: 'javaScript', code: e.currentTarget.value } })}
					></textarea>
				{/key}
			{:else if action.kind === 'other'}
				<p class="text-sm text-fg-muted">{action.description}. Lectrix keeps it as it is unless you pick another.</p>
			{/if}
		{/if}
	{/if}
</div>

<style>
	.prop-row {
		display: flex;
		align-items: center;
		gap: 8px;
	}
	.prop-label {
		width: 76px;
		flex-shrink: 0;
		font-size: var(--text-sm);
	}
</style>

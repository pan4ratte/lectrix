<script lang="ts">
	// The form fields of one page (section 6.15), in the page's turned layer, laid out in page
	// points scaled to CSS pixels. What a field shows is the page's own pixels: Rust draws its
	// appearance. Over each field lies a control, transparent (or tinted) until it is used: an
	// editor over a text field while it is typed in, the list of a list box while it has the
	// focus. A text or list change is sent as the field is left (or with Enter), a checkbox,
	// radio button or dropdown change at once; each is one undo step. With the form's scripts
	// on, a number field takes only what its keystroke script would, and a date field has a
	// calendar.
	import Dropdown from '#lib/components/Dropdown.svelte';
	import { tools } from '#lib/features/annotations/state.svelte.ts';
	import type { FormField } from '#lib/ipc/index.ts';
	import { app } from '#lib/stores/app.svelte.ts';
	import type { DocTab } from '#lib/stores/doc.svelte.ts';

	import { askToSign } from '#lib/features/signatures/sign.ts';
	import { signable } from '#lib/features/signatures/signing.ts';

	import { fieldControl, fill, focusAcrossPages } from './actions.ts';
	import DatePicker from './DatePicker.svelte';
	import {
		FIELD_PADDING,
		datePickable,
		editorFontSize,
		fieldFrame,
		fieldLabel,
		fillable,
		keyAccepts,
		radioGroup,
		readDate,
		sameChoice,
		suggestions,
		toggleChoice,
		writeDate,
		type CalendarDay
	} from './fields.ts';

	interface Props {
		tab: DocTab;
		index: number;
		/** CSS pixels per page point. */
		k: number;
	}

	let { tab, index, k }: Props = $props();

	const fields = $derived.by(() => {
		void tab.textVersion;
		void tab.state.revision;
		// Where a signature is being placed, only signature fields take clicks.
		return tab.signing ? [] : tab.fieldsOn(index).filter(fillable);
	});
	/** Empty signature fields: a click signs in them (section 6.17), but Fill & Sign draws
	 * over them as over the page. */
	const toSign = $derived.by(() => {
		void tab.textVersion;
		void tab.state.revision;
		return tab.fillSign ? [] : tab.fieldsOn(index).filter(signable);
	});
	/** Fields take the pointer with the Select tool; the other tools draw over them. */
	const live = $derived(tools.tool === 'select');
	const tinted = $derived(app.settings?.highlightFields !== false);
	/** Where Tab stops on this page: each field once, a radio button field at its button
	 * that is on (else its first). */
	const stops = $derived(
		fields.filter((f) => {
			if (f.kind !== 'radio') return true;
			const group = radioGroup(fields, f);
			return f.id === (group.find((g) => g.checked) ?? group[0])?.id;
		})
	);

	/** What is typed in a text field or an editable dropdown, by widget id, until it is sent. */
	let typed = $state<Record<number, string>>({});
	/** What is chosen in a list box, by widget id, until it is sent. */
	let chosen = $state<Record<number, string[]>>({});
	/** The field with the focus. */
	let focused = $state<number | null>(null);
	/** The item marked in the open list (a list box's, or an editable dropdown's items). */
	let marked = $state(0);
	/** An editable dropdown whose items are hidden (Esc), until something is typed. */
	let itemsHidden = $state(false);
	/** The date field whose calendar is open. */
	let dateOpen = $state<number | null>(null);

	function key(f: FormField) {
		return `${tab.key}:${index}:${f.id}`;
	}

	function focusField(f: FormField) {
		fieldControl(tab, index, f.id)?.focus();
	}

	/** Tab and Shift+Tab: the next field in the page's order, then on the next page. */
	function onTab(event: KeyboardEvent, f: FormField) {
		event.preventDefault();
		const from = f.kind === 'radio' ? stops.findIndex((s) => s.kind === 'radio' && s.name === f.name) : stops.findIndex((s) => s.id === f.id);
		const step = event.shiftKey ? -1 : 1;
		const next = stops[from + step];
		if (f.kind === 'text' || f.editable) commitText(f);
		if (f.kind === 'list') commitList(f);
		if (next) focusField(next);
		else void focusAcrossPages(tab, index, step);
	}

	// ----- text fields and editable dropdowns -----

	function textOf(f: FormField) {
		return typed[f.id] ?? f.text;
	}

	function commitText(f: FormField) {
		const text = typed[f.id];
		if (text === undefined) return;
		delete typed[f.id];
		if (f.kind === 'combo') {
			const item = f.options.find((o) => o.label === text || o.value === text);
			if (item) {
				if (!sameChoice([item.value], f.selected) || f.text) void fill(tab, index, f, { kind: 'choice', values: [item.value] });
				return;
			}
		}
		if (text !== f.text) void fill(tab, index, f, { kind: 'text', text });
	}

	function pickItem(f: FormField, value: string) {
		delete typed[f.id];
		itemsHidden = true;
		if (!sameChoice([value], f.selected) || f.text) void fill(tab, index, f, { kind: 'choice', values: [value] });
	}

	function onTextKey(event: KeyboardEvent, f: FormField) {
		const items = f.kind === 'combo' && !itemsHidden ? suggestions(f, typed[f.id] ?? '') : [];
		if (event.key === 'Tab') {
			onTab(event, f);
		} else if (event.key === 'Escape') {
			event.preventDefault();
			if (items.length) {
				itemsHidden = true;
				return;
			}
			delete typed[f.id];
			(event.currentTarget as HTMLElement).blur();
			tab.viewer?.focus();
		} else if (event.key === 'ArrowDown' && event.altKey && dateFormat(f)) {
			event.preventDefault();
			dateOpen = f.id;
		} else if (f.kind === 'combo' && (event.key === 'ArrowDown' || event.key === 'ArrowUp')) {
			event.preventDefault();
			if (itemsHidden) {
				itemsHidden = false;
				marked = 0;
			} else if (items.length) {
				marked = (marked + (event.key === 'ArrowDown' ? 1 : -1) + items.length) % items.length;
			}
		} else if (event.key === 'Enter' && (!f.multiline || event.ctrlKey)) {
			event.preventDefault();
			const item = items[marked];
			if (item && typed[f.id] !== undefined) pickItem(f, item.value);
			else commitText(f);
		}
	}

	function onTextInput(event: Event, f: FormField) {
		const el = event.currentTarget as HTMLInputElement | HTMLTextAreaElement;
		if (!keyAccepts(f.keys, el.value)) {
			// What the form's keystroke script would refuse (a letter in a number field)
			// isn't typed: the text goes back as it was, the caret where it was.
			const before = textOf(f);
			const at = Math.max(0, (el.selectionStart ?? before.length) - (el.value.length - before.length));
			el.value = before;
			el.setSelectionRange(at, at);
			return;
		}
		typed[f.id] = el.value;
		itemsHidden = false;
		marked = 0;
	}

	/** The date format of a field the calendar can fill in, if it is one. */
	function dateFormat(f: FormField): string | null {
		return f.kind === 'text' && f.dateFormat && datePickable(f.dateFormat) ? f.dateFormat : null;
	}

	function pickDate(f: FormField, format: string, day: CalendarDay) {
		delete typed[f.id];
		const text = writeDate(format, day);
		if (text !== f.text) void fill(tab, index, f, { kind: 'text', text });
		focusField(f);
	}

	// ----- checkboxes and radio buttons -----

	function toggle(f: FormField) {
		if (f.kind === 'radio' && f.checked && !f.canUncheck) return;
		void fill(tab, index, f, { kind: 'checked', checked: !f.checked });
	}

	function onButtonKey(event: KeyboardEvent, f: FormField) {
		if (event.key === 'Tab') {
			onTab(event, f);
			return;
		}
		if (f.kind !== 'radio') return;
		const step = event.key === 'ArrowDown' || event.key === 'ArrowRight' ? 1 : event.key === 'ArrowUp' || event.key === 'ArrowLeft' ? -1 : 0;
		if (!step) return;
		event.preventDefault();
		const group = radioGroup(fields, f);
		const at = group.findIndex((g) => g.id === f.id);
		const next = group[(at + step + group.length) % group.length];
		if (!next) return;
		focusField(next);
		if (!next.checked) void fill(tab, index, next, { kind: 'checked', checked: true });
	}

	// ----- list boxes -----

	/** A list box without the focus is scrolled as the page draws it: from its top item. */
	function showFrom(node: HTMLElement, at: { top: number; open: boolean }) {
		const apply = ({ top, open }: { top: number; open: boolean }) => {
			if (!open) node.scrollTop = (node.children[top] as HTMLElement | undefined)?.offsetTop ?? 0;
		};
		apply(at);
		return { update: apply };
	}

	function choiceOf(f: FormField) {
		return chosen[f.id] ?? f.selected;
	}

	function commitList(f: FormField) {
		const values = chosen[f.id];
		if (values === undefined) return;
		delete chosen[f.id];
		if (!sameChoice(values, f.selected)) void fill(tab, index, f, { kind: 'choice', values });
	}

	function chooseItem(f: FormField, i: number, add: boolean) {
		const item = f.options[i];
		if (!item) return;
		marked = i;
		chosen[f.id] = toggleChoice(choiceOf(f), item.value, f.multiSelect, add);
	}

	function onListKey(event: KeyboardEvent, f: FormField) {
		if (event.key === 'Tab') {
			onTab(event, f);
			return;
		}
		const n = f.options.length;
		if (!n) return;
		const moves: Record<string, number> = { ArrowDown: marked + 1, ArrowUp: marked - 1, Home: 0, End: n - 1 };
		const to = moves[event.key];
		if (to !== undefined) {
			event.preventDefault();
			const i = Math.min(n - 1, Math.max(0, to));
			if (f.multiSelect) marked = i;
			else chooseItem(f, i, false);
			document.getElementById(`${key(f)}:${i}`)?.scrollIntoView({ block: 'nearest' });
		} else if (event.key === ' ' && f.multiSelect) {
			event.preventDefault();
			chooseItem(f, marked, true);
		} else if (event.key === 'Enter') {
			event.preventDefault();
			commitList(f);
		} else if (event.key === 'Escape') {
			event.preventDefault();
			delete chosen[f.id];
			(event.currentTarget as HTMLElement).blur();
			tab.viewer?.focus();
		}
	}

	function onFocus(f: FormField) {
		focused = f.id;
		itemsHidden = false;
		marked = f.kind === 'list' ? Math.max(0, f.options.findIndex((o) => f.selected.includes(o.value))) : 0;
		// The keyboard is the field's: nothing else on the page stays selected.
		tab.selection = null;
		tab.caret = null;
		tab.selectedAnnotation = null;
	}

	function onBlur(f: FormField) {
		if (focused === f.id) focused = null;
		if (f.kind === 'list') commitList(f);
		else if (f.kind === 'text' || f.editable) commitText(f);
	}
</script>

<div class="pointer-events-none absolute inset-0" data-field-layer>
	{#each toSign as f (f.id)}
		{@const fr = fieldFrame(f)}
		<button
			type="button"
			class="sign-field"
			class:form-field-tint={tinted || tab.signing}
			class:pointer-events-auto={live}
			style:left="{f.rect[0] * k}px"
			style:top="{f.rect[1] * k}px"
			style:width="{(f.rect[2] - f.rect[0]) * k}px"
			style:height="{(f.rect[3] - f.rect[1]) * k}px"
			aria-label="Sign: {fieldLabel(f)}"
			data-tip={f.tooltip ?? 'Sign here with a certificate'}
			data-form-field={key(f)}
			data-sign-field={f.id}
			onclick={() => void askToSign(tab, { kind: 'field', page: index, id: f.id }, [fr.across, fr.down], fieldLabel(f))}
		></button>
	{/each}
	{#each fields as f (f.id)}
		{@const fr = fieldFrame(f)}
		{@const size = editorFontSize(f, fr.down) * k}
		<div
			class="form-field"
			class:form-field-tint={tinted && focused !== f.id}
			class:form-field-required={tinted && f.required}
			class:pointer-events-auto={live}
			style:left="{fr.x * k}px"
			style:top="{fr.y * k}px"
			style:width="{fr.across * k}px"
			style:height="{fr.down * k}px"
			style:transform={fr.turn ? `rotate(${-fr.turn}deg)` : undefined}
			style:--field-background={f.background ?? undefined}
			style:--field-color={f.color ?? undefined}
			style:--field-size="{size}px"
			style:--field-padding="{FIELD_PADDING * k}px"
			data-form-field={key(f)}
			data-tip={f.tooltip ?? undefined}
		>
			{#if f.kind === 'text' && f.multiline}
				<textarea
					class="form-input"
					style:text-align={f.align}
					value={textOf(f)}
					aria-label={fieldLabel(f)}
					aria-required={f.required}
					maxlength={f.maxLen ?? undefined}
					spellcheck="true"
					onfocus={() => onFocus(f)}
					onblur={() => onBlur(f)}
					oninput={(e) => onTextInput(e, f)}
					onkeydown={(e) => onTextKey(e, f)}
				></textarea>
			{:else if f.kind === 'text' || (f.kind === 'combo' && f.editable)}
				{@const items = f.kind === 'combo' && focused === f.id && !itemsHidden ? suggestions(f, typed[f.id] ?? '') : []}
				<input
					class="form-input"
					style:text-align={f.align}
					type={f.password ? 'password' : 'text'}
					value={textOf(f)}
					aria-label={fieldLabel(f)}
					aria-required={f.required}
					role={f.kind === 'combo' ? 'combobox' : undefined}
					aria-expanded={f.kind === 'combo' ? items.length > 0 : undefined}
					aria-controls={f.kind === 'combo' ? `${key(f)}:items` : undefined}
					aria-activedescendant={items.length ? `${key(f)}:${marked}` : undefined}
					autocomplete="off"
					maxlength={f.maxLen ?? undefined}
					spellcheck={!f.password && !f.comb}
					onfocus={() => onFocus(f)}
					onblur={() => onBlur(f)}
					oninput={(e) => onTextInput(e, f)}
					onkeydown={(e) => onTextKey(e, f)}
				/>
				{@const format = dateFormat(f)}
				{#if format}
					<DatePicker
						label={fieldLabel(f)}
						value={readDate(format, textOf(f))}
						bind:open={() => dateOpen === f.id, (open) => (dateOpen = open ? f.id : null)}
						onpick={(day) => pickDate(f, format, day)}
					/>
				{/if}
				{#if items.length}
					<ul class="form-items" id="{key(f)}:items" role="listbox" aria-label={fieldLabel(f)}>
						{#each items as item, i (item.value)}
							<!-- The keyboard stays in the field, which marks the items (aria-activedescendant). -->
							<!-- svelte-ignore a11y_click_events_have_key_events -->
							<li
								id="{key(f)}:{i}"
								role="option"
								aria-selected={i === marked}
								class:form-item-marked={i === marked}
								onpointerdown={(e) => e.preventDefault()}
								onclick={() => pickItem(f, item.value)}
							>
								{item.label}
							</li>
						{/each}
					</ul>
				{/if}
			{:else if f.kind === 'checkbox' || f.kind === 'radio'}
				<button
					type="button"
					class="form-button"
					role={f.kind}
					aria-checked={f.checked}
					aria-label={fieldLabel(f)}
					aria-required={f.required}
					tabindex={f.kind === 'radio' && !stops.some((s) => s.id === f.id) ? -1 : 0}
					onfocus={() => onFocus(f)}
					onblur={() => onBlur(f)}
					onclick={() => toggle(f)}
					onkeydown={(e) => onButtonKey(e, f)}
				></button>
			{:else if f.kind === 'combo'}
				<!-- Tab is the field's, so a dropdown's button goes on to the next field. -->
				<div class="contents" onkeydown={(e) => e.key === 'Tab' && onTab(e, f)} onfocusin={() => onFocus(f)} onfocusout={() => onBlur(f)} role="presentation">
					<Dropdown
						value={f.selected[0] ?? ''}
						options={f.options.map((o) => ({ value: o.value, label: o.label }))}
						label={fieldLabel(f)}
						class="form-dropdown"
						onchange={(value) => pickItem(f, value)}
					/>
				</div>
			{:else if f.kind === 'list'}
				{@const values = choiceOf(f)}
				<div
					class="form-list"
					class:form-list-open={focused === f.id}
					role="listbox"
					tabindex="0"
					aria-label={fieldLabel(f)}
					aria-required={f.required}
					aria-multiselectable={f.multiSelect}
					aria-activedescendant={focused === f.id ? `${key(f)}:${marked}` : undefined}
					onfocus={() => onFocus(f)}
					onblur={() => onBlur(f)}
					onkeydown={(e) => onListKey(e, f)}
					use:showFrom={{ top: f.topIndex, open: focused === f.id }}
				>
					<!-- The items lie over the page's own rows, unseen until the list has the
					     focus, so the first click chooses the item under it. -->
					{#each f.options as item, i (item.value)}
						<!-- The list keeps the keyboard and marks its items (aria-activedescendant). -->
						<!-- svelte-ignore a11y_click_events_have_key_events, a11y_interactive_supports_focus -->
						<div
							id="{key(f)}:{i}"
							role="option"
							aria-selected={values.includes(item.value)}
							class="form-list-item"
							class:form-item-chosen={values.includes(item.value)}
							class:form-item-marked={focused === f.id && i === marked}
							onpointerdown={(e) => focused === f.id && e.preventDefault()}
							onclick={(e) => chooseItem(f, i, e.ctrlKey || e.metaKey)}
						>
							{item.label}
						</div>
					{/each}
				</div>
			{/if}
		</div>
	{/each}
</div>

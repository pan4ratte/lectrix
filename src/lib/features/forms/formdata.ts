// The messages and the question of form data and the flattened copy (section 6.15), apart
// from the actions (data.ts) so they can be tested.

import type { FlattenInfo, FlattenedSaved, FormImportReport } from '#lib/ipc/index.ts';
import { pdfaName } from '#lib/format.ts';

/** How many names a message lists before "and 3 more". */
const NAMES_SHOWN = 3;

function count(n: number, one: string, many: string): string {
	return n === 1 ? `1 ${one}` : `${n.toLocaleString()} ${many}`;
}

/** Names, quoted, the first few of them. */
function names(list: string[]): string {
	const shown = list.slice(0, NAMES_SHOWN).map((n) => `“${n}”`);
	const more = list.length - shown.length;
	return more > 0 ? `${shown.join(', ')} and ${more.toLocaleString()} more` : shown.join(', ');
}

/** What importing `file` did, for a notification. */
export function importedMessage(file: string, report: FormImportReport) {
	const left: string[] = [];
	const refused = report.refused.length;
	const unknown = report.unknown.length;
	if (refused > 0) left.push(`${names(report.refused)}, which can’t take ${refused === 1 ? 'its value' : 'their values'}`);
	if (unknown > 0) left.push(`${count(unknown, 'value', 'values')} for fields this form doesn’t have`);
	const notes = left.length > 0 ? `Not filled in: ${left.join(', and ')}.` : undefined;
	if (report.filled > 0) {
		return {
			kind: 'done' as const,
			message: `Filled in ${count(report.filled, 'field', 'fields')} from ${file}.`,
			suggestion: notes
		};
	}
	if (report.unchanged > 0) {
		return { kind: 'info' as const, message: `The form has the values in ${file} already.`, suggestion: notes };
	}
	return {
		kind: 'error' as const,
		message: `None of the values in ${file} could be filled in.`,
		suggestion: refused > 0 ? notes : 'The file may be for another form: its fields have other names than this one’s.'
	};
}

/** What exporting form data did, for a notification. */
export function exportedMessage(file: string, fields: number) {
	return {
		kind: 'done' as const,
		message: `Exported the values of ${count(fields, 'field', 'fields')} to ${file}.`,
		suggestion: 'Import form data, in Lectrix, Acrobat or another app, fills a form in with them.'
	};
}

/** Said when a document has nothing a flattened copy would draw in. */
export function nothingToFlattenMessage(name: string) {
	return {
		kind: 'info' as const,
		message: `${name} has no form fields or annotations to flatten.`,
		suggestion: 'A flattened copy draws a form’s fields, and if asked its annotations, into the pages.'
	};
}

/** The question before a flattened copy is saved: what it draws into its pages. */
export function flattenQuestion(name: string, info: FlattenInfo) {
	const annotations = count(info.annotations, 'annotation', 'annotations');
	if (info.fields === 0) {
		return {
			title: 'Save a flattened copy?',
			message: `The copy shows the ${annotations} of ${name} drawn into its pages as they print, so they look the same in every app and can’t be changed. ${name} stays as it is.`,
			buttons: [
				{ id: 'all', label: 'Save copy…', primary: true },
				{ id: 'cancel', label: 'Cancel' }
			],
			cancel: 'cancel'
		};
	}
	const message = `The copy shows the form fields of ${name} drawn into its pages as they print, so it looks the same in every app and can’t be filled in any more. ${name} stays as it is.`;
	if (info.annotations === 0) {
		return {
			title: 'Save a flattened copy?',
			message,
			buttons: [
				{ id: 'fields', label: 'Save copy…', primary: true },
				{ id: 'cancel', label: 'Cancel' }
			],
			cancel: 'cancel'
		};
	}
	return {
		title: 'Save a flattened copy?',
		message,
		detail: `Its ${annotations} can be drawn in too, or stay annotations.`,
		buttons: [
			{ id: 'fields', label: 'Fields only…', primary: true },
			{ id: 'all', label: 'Fields and annotations…' },
			{ id: 'cancel', label: 'Cancel' }
		],
		cancel: 'cancel'
	};
}

/** What saving a flattened copy did, for a notification. */
export function flattenedMessage(saved: FlattenedSaved) {
	const what = [
		saved.flattened.fields > 0 ? 'form fields' : null,
		saved.flattened.annotations > 0 ? 'annotations' : null
	]
		.filter(Boolean)
		.join(' and ');
	const pdfa = saved.pdfaRemoved
		? ` It no longer claims to be ${pdfaName(saved.pdfaRemoved)}.`
		: '';
	return {
		kind: 'done' as const,
		message: `Saved ${saved.name}, with its ${what || 'fields'} drawn into its pages.`,
		suggestion: `It shows and prints the same in every app.${pdfa}`
	};
}

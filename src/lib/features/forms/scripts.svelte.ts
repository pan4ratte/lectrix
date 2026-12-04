// Scripts in forms (section 6.15, ADR 0039). Rust runs them; this window turns them on for
// its documents as Settings > Viewing > Forms > Run scripts in forms says, tells Rust which
// page is shown (for pages' open and close actions), and answers what the scripts ask:
// a message (`app.alert`) in a dialog of its own, a web page only if the user agrees,
// printing in the Print dialog. What Lectrix refuses (mail, submitting, other menu items)
// is said once a document.

import { openPrint } from '#lib/features/print/actions.ts';
import {
	answerFormAlert,
	formPageShown,
	openFormLink,
	setFormScripts,
	toAppError,
	type DocumentChange,
	type FormAlert,
	type FormAlertButton,
	type FormAlertButtons,
	type FormLink,
	type FormRefusal,
	type FormRefused
} from '#lib/ipc/index.ts';
import { app } from '#lib/stores/app.svelte.ts';
import type { DocModel, DocTab } from '#lib/stores/doc.svelte.ts';

/** A question of a form's script on screen: a message, or a web page to open. */
export type ScriptQuestion = { kind: 'alert'; alert: FormAlert; name: string } | { kind: 'link'; link: FormLink; name: string };

/** The questions of forms' scripts, the first on screen: one at a time, as they came. */
class ScriptQuestions {
	queue = $state<ScriptQuestion[]>([]);

	get current(): ScriptQuestion | null {
		return this.queue[0] ?? null;
	}

	add(question: ScriptQuestion) {
		this.queue = [...this.queue, question];
	}

	/** Takes the question on screen away, once answered. */
	done(question: ScriptQuestion) {
		this.queue = this.queue.filter((q) => q !== question);
	}
}

export const scriptQuestions = new ScriptQuestions();

/** The buttons of a message, in their order (the main one first), with the one Escape or
 * closing the dialog answers, as Acrobat answers it. */
export function alertButtons(group: FormAlertButtons): { buttons: { id: FormAlertButton; label: string }[]; closed: FormAlertButton } {
	switch (group) {
		case 'ok':
			return { buttons: [{ id: 'ok', label: 'OK' }], closed: 'ok' };
		case 'okCancel':
			return {
				buttons: [
					{ id: 'ok', label: 'OK' },
					{ id: 'cancel', label: 'Cancel' }
				],
				closed: 'cancel'
			};
		case 'yesNo':
			return {
				buttons: [
					{ id: 'yes', label: 'Yes' },
					{ id: 'no', label: 'No' }
				],
				closed: 'no'
			};
		case 'yesNoCancel':
			return {
				buttons: [
					{ id: 'yes', label: 'Yes' },
					{ id: 'no', label: 'No' },
					{ id: 'cancel', label: 'Cancel' }
				],
				closed: 'cancel'
			};
	}
}

/** Answers the message on screen. */
export function answerAlert(question: ScriptQuestion & { kind: 'alert' }, button: FormAlertButton, checked: boolean) {
	scriptQuestions.done(question);
	// A rehearsal (Debug menu) has no script waiting.
	if (question.alert.token === 0) return;
	void answerFormAlert(question.alert.token, button, checked).catch(() => {});
}

/** Answers the question whether to open a web page. */
export function answerLink(question: ScriptQuestion & { kind: 'link' }, open: boolean) {
	scriptQuestions.done(question);
	if (question.link.token === 0) return;
	openFormLink(question.link.token, open).then(
		() => {
			if (open) app.notify({ kind: 'info', message: 'Opened in your browser', suggestion: question.link.url }, 5000);
		},
		(e) => app.showError(toAppError(e))
	);
}

function docOf(id: number): { tab: DocTab; doc: DocModel } | null {
	const tab = app.tabs.find((t) => t.id === id);
	return tab ? { tab, doc: tab.doc } : null;
}

function nameOf(id: number): string {
	return docOf(id)?.tab.name ?? 'a document';
}

/** A form's script shows a message. */
export function scriptAlert(alert: FormAlert) {
	scriptQuestions.add({ kind: 'alert', alert, name: nameOf(alert.document) });
}

/** A form's script asks to open a web page. */
export function scriptLink(link: FormLink) {
	scriptQuestions.add({ kind: 'link', link, name: nameOf(link.document) });
}

/** A form's script asks to print its document: the Print dialog opens for it. */
export function scriptPrint(id: number) {
	const found = docOf(id);
	if (found && app.printRequest === null) openPrint(found.tab);
}

/** What a refusal is called in the notice. */
function refusalText(action: FormRefusal): string {
	switch (action.kind) {
		case 'mail':
			return 'send it by email';
		case 'submit':
			return 'send what was filled in';
		case 'menuItem':
			return `use the “${action.item}” command`;
		case 'link':
			return `open ${action.url}`;
	}
}

/** Says what a form's script asked that Lectrix doesn't let scripts do: once a document. */
export function scriptRefused(event: FormRefused) {
	const found = docOf(event.document);
	if (!found || found.doc.scriptRefusalTold) return;
	found.doc.scriptRefusalTold = true;
	notifyScriptRefused(found.tab.name, event.action);
}

export function notifyScriptRefused(name: string, action: FormRefusal) {
	app.notify(
		{
			kind: 'info',
			message: `The form in ${name} asked to ${refusalText(action)}, which Lectrix doesn’t let forms do.`,
			suggestion:
				action.kind === 'submit' || action.kind === 'mail'
					? 'Save the filled-in form and send the file as its instructions say.'
					: 'Everything else in the form works as usual.'
		},
		12000
	);
}

/** Takes what scripts changed into the document's views. */
function changed(doc: DocModel, change: DocumentChange | null) {
	if (!change) return;
	const tab = [...doc.views][0];
	if (tab) tab.applyChange(change);
}

/** Documents whose scripts are being turned on or off now. */
const switching = new Set<DocModel>();

/**
 * Turns the scripts of this window's documents with a form on or off, as `on` says (the
 * setting). Each is turned on once: a document whose tab came from another window has them
 * on already, and only its host changes.
 */
export function syncScripts(docs: Iterable<DocModel>, on: boolean) {
	for (const doc of docs) {
		const want = on && doc.hasForm;
		if (want === doc.scriptsOn || switching.has(doc)) continue;
		switching.add(doc);
		const id = doc.id;
		void (async () => {
			try {
				const change = await setFormScripts(id, want);
				doc.forgetText();
				doc.scriptsOn = want;
				doc.scriptPage = null;
				changed(doc, change);
			} catch {
				// The document was closed meanwhile; nothing to do.
			} finally {
				switching.delete(doc);
			}
		})();
	}
}

/** Tells Rust that `page` of `tab`'s document is the one shown, if its form has scripts
 * for pages. */
export function pageShown(tab: DocTab, page: number) {
	const doc = tab.doc;
	if (!doc.scriptsOn || !doc.pageScripts || doc.scriptPage === page) return;
	doc.scriptPage = page;
	formPageShown(doc.id, page).then(
		(change) => changed(doc, change),
		() => {}
	);
}

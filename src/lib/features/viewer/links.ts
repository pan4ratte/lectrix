// Links on a page, and following them (section 6.1); bookmarks are followed the same way
// (section 6.2). A place in this document is gone to, and a web address opens in the
// system's browser. A form's push button is pressed: its Reset Form action, or with the
// form's scripts on its script (section 6.15). Another file, another action or an address
// of another kind is described in a notification: Lectrix opens no files.

import { openLink, toAppError, type BookmarkTarget, type LinkPlace, type PageLink } from '#lib/ipc/index.ts';
import { app } from '#lib/stores/app.svelte.ts';
import type { DocTab } from '#lib/stores/doc.svelte.ts';

import { pressButton } from '#lib/features/forms/actions.ts';

import { pageName } from './pagebox.ts';

/** The link at a point of its page (page points); of links that overlap, the one on top. */
export function linkAt(links: readonly PageLink[], x: number, y: number): PageLink | null {
	for (let i = links.length - 1; i >= 0; i--) {
		const [x0, y0, x1, y1] = links[i]!.rect;
		if (x >= x0 && x <= x1 && y >= y0 && y <= y1) return links[i]!;
	}
	return null;
}

/** What is said of a target that is not followed: `message`, and what to do about it. */
export interface TargetNotice {
	kind: 'info' | 'error';
	message: string;
	suggestion?: string;
	/** A web address to offer for copying. */
	uri?: string;
}

/**
 * What to tell the user about the target of `what` ("bookmark" or "link") when it is not
 * a place in this document; null when it is one, or when it does nothing.
 */
export function targetNotice(target: BookmarkTarget, what: 'bookmark' | 'link' | 'button'): TargetNotice | null {
	switch (target.kind) {
		case 'page':
		case 'none':
			return null;
		case 'uri':
			// A web address opens in the browser (`follow`); what gets here is an address of
			// another kind (mail, a file).
			return {
				kind: 'info',
				message: `This ${what} leads to: ${target.uri}`,
				suggestion: 'Lectrix opens web addresses only. Copy it to use it elsewhere.',
				uri: target.uri
			};
		case 'broken':
			return {
				kind: 'error',
				message: `This ${what}’s destination doesn’t exist in this document.`,
				suggestion: what === 'bookmark' ? 'Use “Set destination to current view” to point it somewhere.' : undefined
			};
		case 'file':
			return {
				kind: 'info',
				message: `This ${what} opens another file${target.file ? `: ${target.file}` : ''}.`,
				suggestion: 'Lectrix doesn’t follow links to other files.'
			};
		case 'action':
			if (what === 'button' && target.action === 'JavaScript') {
				return {
					kind: 'info',
					message: 'This button runs a script of the form, and scripts in forms are turned off.',
					suggestion: 'Turn them on in Settings > Forms and signatures.'
				};
			}
			return {
				kind: 'info',
				message: `This ${what} runs a ${target.action || 'custom'} action, which Lectrix doesn’t do.`
			};
	}
}

/** Whether a push button whose action is `action` is pressed in Lectrix: a Reset Form
 * action always, a script with the form's scripts on. */
export function pressable(action: string, scriptsOn: boolean): boolean {
	return action === 'ResetForm' || (scriptsOn && action === 'JavaScript');
}

/** A web address Lectrix opens in the browser: http or https. (Rust decides; this only
 * saves asking it about the rest.) */
export function isWebAddress(uri: string): boolean {
	return /^https?:\/\/\S+$/i.test(uri);
}

/**
 * Follows the target of a bookmark or a link that was clicked: goes to a place in this
 * document (recorded in back/forward history, and glided to unless Settings say
 * otherwise), opens a web address in the system's browser, saying which
 * address that was, and says what anything else is. `from` is where the document has the
 * target: Rust opens only an address it finds there.
 */
export function follow(tab: DocTab, target: BookmarkTarget, from: LinkPlace, button: number | null = null) {
	if (button !== null && from.kind === 'page' && target.kind === 'action' && pressable(target.action, tab.doc.scriptsOn)) {
		void pressButton(tab, from.page, button);
		return;
	}
	if (target.kind === 'page') {
		const smooth = app.settings?.smoothBookmarkScroll !== false;
		tab.viewer?.goToPoint(target.page, target.x, target.y, from.kind === 'bookmark' ? { smooth, bookmark: true } : { smooth });
		return;
	}
	if (target.kind === 'uri' && isWebAddress(target.uri)) {
		void openInBrowser(tab, from, target.uri);
		return;
	}
	const notice = targetNotice(target, from.kind === 'bookmark' ? 'bookmark' : button !== null ? 'button' : 'link');
	if (!notice) return;
	const uri = notice.uri;
	app.notify({
		kind: notice.kind,
		message: notice.message,
		suggestion: notice.suggestion,
		actions: uri === undefined ? undefined : [{ label: 'Copy link', run: () => void copyLink(uri) }]
	});
}

async function openInBrowser(tab: DocTab, from: LinkPlace, uri: string) {
	try {
		await openLink(tab.id, from, uri);
		app.notify({ kind: 'done', topic: 'browser', message: 'Opened in your browser.', suggestion: uri });
	} catch (e) {
		app.showError(toAppError(e), { label: 'Copy link', run: () => void copyLink(uri) });
	}
}

/** The longest address a preview shows whole. */
const PREVIEW_ADDRESS = 160;

/**
 * Where a link leads, for the tooltip on it (section 6.1): the page by its label
 * (`labels`), else by its number, a web or other address, or what else it does.
 * Empty for a link that does nothing.
 */
export function linkPreview(target: BookmarkTarget, labels: readonly string[] | null, button: { scriptsOn: boolean } | null = null): string {
	switch (target.kind) {
		case 'page':
			return `Page ${pageName(target.page, labels)}`;
		case 'uri':
			return target.uri.length > PREVIEW_ADDRESS ? `${target.uri.slice(0, PREVIEW_ADDRESS)}…` : target.uri;
		case 'file':
			return target.file ? `Another file: ${target.file}` : 'Another file';
		case 'action':
			if (button && target.action === 'ResetForm') return 'Clears fields of the form';
			if (button && target.action === 'JavaScript') {
				return button.scriptsOn ? 'Runs a script of the form' : 'Runs a script of the form; scripts in forms are off';
			}
			return `${target.action || 'Custom'} action, which Lectrix doesn’t run`;
		case 'broken':
			return 'Leads nowhere in this document';
		case 'none':
			return '';
	}
}

export async function copyLink(uri: string) {
	try {
		await navigator.clipboard.writeText(uri);
		app.notify({ kind: 'done', topic: 'copied', message: 'Link copied.' });
	} catch {
		app.notify({ kind: 'error', message: 'The link couldn’t be copied to the clipboard.', suggestion: 'Try again.' });
	}
}

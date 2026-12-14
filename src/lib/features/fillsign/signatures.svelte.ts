// Fill & Sign's signature and initials (section 6.15, ADR 0045): the ones kept in Lectrix's
// data folder for the next document, and those made for this session only. Rust keeps
// them (`signatures.json`, never sent anywhere); this holds them for the bar, the dialog
// and the pages, in every tab.

import { getSavedSignatures, keepSignature, toAppError, type SignatureInkInput, type SignatureSlot } from '#lib/ipc/index.ts';
import { app } from '#lib/stores/app.svelte.ts';

/** The pixels of a picture's PNG, from its header; null if it is not a PNG. */
export function pngSize(base64: string): { width: number; height: number } | null {
	try {
		const head = atob(base64.slice(0, 44));
		if (!head.startsWith('\x89PNG')) return null;
		const at = (i: number) => ((head.charCodeAt(i) << 24) | (head.charCodeAt(i + 1) << 16) | (head.charCodeAt(i + 2) << 8) | head.charCodeAt(i + 3)) >>> 0;
		const width = at(16);
		const height = at(20);
		return width > 0 && height > 0 ? { width, height } : null;
	} catch {
		return null;
	}
}

function typedMetrics(text: string, font: string): { width: number; high: number } {
	const ctx = document.createElement('canvas').getContext('2d');
	if (!ctx) return { width: text.length * 50, high: 120 };
	ctx.font = font ? `100px "${font.replace(/"/g, '')}", cursive` : '100px serif';
	const m = ctx.measureText(text);
	return { width: m.width, high: (m.fontBoundingBoxAscent || 90) + (m.fontBoundingBoxDescent || 30) };
}

/** How wide a typed signature is for its height, in `font` (an installed one), as near as
 * the webview measures it: Rust makes the font's ascent to descent the height. */
export function measureTyped(text: string, font: string): number {
	const { width, high } = typedMetrics(text, font);
	return Math.max(0.2, width / high);
}

/** The font size that makes a typed signature `height` high, as Rust draws it. */
export function typedFontSize(font: string, height: number): number {
	return (height * 100) / typedMetrics('A', font).high;
}

/** How wide a signature is for its height. */
export function aspectOf(ink: SignatureInkInput): number {
	switch (ink.kind) {
		case 'strokes':
			return ink.height > 0 ? ink.width / ink.height : 3;
		case 'typed':
			return measureTyped(ink.text, ink.font);
		case 'image': {
			const size = pngSize(ink.png);
			return size ? size.width / size.height : 3;
		}
	}
}

class Signatures {
	/** Kept in the data folder, for every document. */
	signature = $state.raw<SignatureInkInput | null>(null);
	initials = $state.raw<SignatureInkInput | null>(null);
	/** Made without "Keep for next time": until Lectrix is closed. */
	private sessionOnly = $state.raw<{ signature: SignatureInkInput | null; initials: SignatureInkInput | null }>({
		signature: null,
		initials: null
	});
	/** The dialog that makes one, and what to do with it once made. */
	dialog = $state<{ slot: SignatureSlot; then: ((ink: SignatureInkInput) => void) | null } | null>(null);
	private loading: Promise<void> | null = null;

	/** Reads the kept ones once. */
	load(): Promise<void> {
		this.loading ??= (async () => {
			try {
				const saved = await getSavedSignatures();
				this.signature = saved.signature;
				this.initials = saved.initials;
			} catch (e) {
				this.loading = null;
				app.showError(toAppError(e));
			}
		})();
		return this.loading;
	}

	/** The signature or initials in use: made this session, else kept. */
	of(slot: SignatureSlot): SignatureInkInput | null {
		return this.sessionOnly[slot] ?? (slot === 'signature' ? this.signature : this.initials);
	}

	/** Whether the one in use is kept for next time. */
	kept(slot: SignatureSlot): boolean {
		return !this.sessionOnly[slot] && (slot === 'signature' ? this.signature : this.initials) !== null;
	}

	/** A new signature or initials: kept in the data folder, or for this session only. */
	async set(slot: SignatureSlot, ink: SignatureInkInput, keep: boolean): Promise<boolean> {
		if (keep) {
			try {
				const saved = await keepSignature(slot, ink);
				this.signature = saved.signature;
				this.initials = saved.initials;
			} catch (e) {
				app.showError(toAppError(e));
				return false;
			}
			this.sessionOnly = { ...this.sessionOnly, [slot]: null };
		} else {
			this.sessionOnly = { ...this.sessionOnly, [slot]: ink };
		}
		return true;
	}

	/** Forgets the signature or initials, kept or not. */
	async clear(slot: SignatureSlot): Promise<void> {
		this.sessionOnly = { ...this.sessionOnly, [slot]: null };
		if ((slot === 'signature' ? this.signature : this.initials) === null) return;
		try {
			const saved = await keepSignature(slot, null);
			this.signature = saved.signature;
			this.initials = saved.initials;
		} catch (e) {
			app.showError(toAppError(e));
		}
	}

	/** Opens the dialog that makes the signature or initials; `then` gets it once made. */
	make(slot: SignatureSlot, then: ((ink: SignatureInkInput) => void) | null = null) {
		this.dialog = { slot, then };
	}
}

export const signatures = new Signatures();

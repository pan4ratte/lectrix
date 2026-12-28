// The rules for notifications, banners and questions that a machine can check
// (docs/spec/notifications.md). The rest of them, how one is worded above all, is for people. (What
// the types hold is not repeated here: the kinds, two buttons at most, no time of its own.)
import { readFileSync, readdirSync } from 'node:fs';
import { join, relative } from 'node:path';
import { fileURLToPath } from 'node:url';

import { describe, expect, it } from 'vitest';

const ROOT = fileURLToPath(new URL('../../..', import.meta.url));

function sources(dir: string, ending: RegExp) {
	return readdirSync(join(ROOT, dir), { recursive: true, encoding: 'utf8' })
		.filter((file) => ending.test(file) && !file.includes('.test.'))
		.map((file) => {
			const path = join(ROOT, dir, file);
			return { file: relative(ROOT, path).replaceAll('\\', '/'), text: readFileSync(path, 'utf8') };
		});
}

const app = sources('src/lib', /\.(ts|svelte)$/);
const rust = sources('src-tauri/src', /\.rs$/);

/** The texts of a field written out in the code (`plain`: a value put into one is "…"). */
const plain = (source: string) => source.replace(/\$\{(?:[^{}]|\{[^{}]*\})*\}/g, '…');
const texts = (source: string, field: string) =>
	[...plain(source).matchAll(new RegExp(`\\b${field}:\\s*(?:'([^'\\n]*)'|\`([^\`]*)\`)`, 'g'))].map((m) => m[1] ?? m[2] ?? '');

/** Notifications shown from the code directly. */
const notified = app.flatMap(({ file, text }) =>
	[...text.matchAll(/\bnotify\(\{([\s\S]*?)\n?\s*\}\)/g)].map((m) => ({ file, text: m[1]! }))
);

/** `file: text` of each notification's `field` that is `bad`. */
const wrong = (field: string, bad: (said: string, source: string) => boolean) =>
	notified.flatMap(({ file, text }) => texts(text, field).filter((said) => bad(said, text)).map((said) => `${file}: ${said}`));

describe('notifications', () => {
	it('are found in the code', () => expect(notified.length).toBeGreaterThan(20));

	it('begin with one short sentence', () => {
		expect(wrong('message', (said) => !/[.…]$/.test(said) || said.length > 90 || /[.!?] [A-Z]/.test(said))).toEqual([]);
	});

	it('have a button for Undo, rather than a sentence on it', () => {
		const said = app.flatMap(({ file, text }) => texts(text, 'suggestion').map((s) => `${file}: ${s}`));
		expect(said.length).toBeGreaterThan(20);
		expect(said.filter((s) => /\bUndo\b/.test(s))).toEqual([]);
	});

	it('that refuse something are not errors', () => {
		expect(wrong('message', (said, source) => /do(es)?n’t (allow|let)/.test(said) && !source.includes("kind: 'refused'"))).toEqual([]);
	});
});

it('banners are all Banner.svelte, notifications all Toasts.svelte', () => {
	const using = (markup: RegExp) => app.filter(({ file, text }) => file.endsWith('.svelte') && markup.test(text)).map((f) => f.file);
	expect(using(/class=(\{\[)?["']banner\b/)).toEqual(['src/lib/components/Banner.svelte']);
	expect(using(/\bnotice-(slot|plain|title|detail)\b/)).toEqual(['src/lib/components/Toasts.svelte']);
});

it('messages have curly apostrophes', () => {
	const straight = /[a-z]'(t|s|re|ll|ve|d)\b/;
	const field = /\b(message|suggestion|title|detail|lead|text)[:=]/;
	const lines = app.flatMap(({ file, text }) => text.split('\n').map((line) => ({ file, line })));
	expect(lines.filter(({ line }) => field.test(line) && new RegExp(`["\`][^"\`]*${straight.source}[^"\`]*["\`]`).test(line))).toEqual([]);
	// What Rust says to the user is a whole sentence.
	const said = rust.flatMap(({ file, text }) => (text.split('#[cfg(test)]')[0]!.match(/"[A-Z][^"\n]*\."/g) ?? []).map((s) => `${file}: ${s}`));
	expect(said.length).toBeGreaterThan(50);
	expect(said.filter((s) => straight.test(s))).toEqual([]);
});

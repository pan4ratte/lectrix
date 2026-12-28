// pdf-cli helpers: generate input files and inspect what the app saved.

import { execFileSync, spawn } from 'node:child_process';
import { existsSync, mkdirSync, rmSync } from 'node:fs';
import { join } from 'node:path';

import { OUT, ROOT } from './app.mjs';

function cliPath() {
	if (process.env.PDF_CLI) return process.env.PDF_CLI;
	for (const profile of ['release', 'debug']) {
		const path = join(ROOT, 'target', profile, 'pdf-cli.exe');
		if (existsSync(path)) return path;
	}
	throw new Error('pdf-cli not found: build it with cargo build -p pdf-cli');
}

export function cli(...args) {
	return execFileSync(cliPath(), args, { encoding: 'utf8' });
}

/** A time server on this computer that signs with a certificate file, until `stop` is called;
 * its address. */
export async function timeServer(certificate, password) {
	const server = spawn(cliPath(), ['time-server', certificate, '--password', password], { stdio: ['ignore', 'pipe', 'inherit'] });
	const address = await new Promise((resolve, reject) => {
		server.stdout.once('data', (line) => resolve(String(line).trim()));
		server.once('exit', (code) => reject(new Error(`the time server ended with ${code}`)));
	});
	return { address, stop: () => server.kill() };
}

/** A fresh generated sample in target/test-output/e2e/<name>; `options` are further
 * `pdf-cli gen` options, such as `['--pdfa', '1b']`. */
export function sample(name, pages = 5, options = []) {
	mkdirSync(OUT, { recursive: true });
	const path = join(OUT, name);
	rmSync(path, { force: true });
	cli('gen', path, '--pages', String(pages), ...options);
	return path;
}

/** A fresh generated e-book in target/test-output/e2e/<name>: `epub`, `protected-epub`,
 * `fb2` or `mobi`. */
export function sampleBook(name, kind) {
	mkdirSync(OUT, { recursive: true });
	const path = join(OUT, name);
	rmSync(path, { force: true });
	cli('sample-book', kind, path);
	return path;
}

/** The outline as `pdf-cli outline show` prints it, one line per bookmark, without ids. */
export function outlineLines(path) {
	return cli('outline', 'show', path)
		.split('\n')
		.filter((l) => l.includes('->'))
		.map((l) => l.replace(/\[\d+\] /, '').trimEnd());
}

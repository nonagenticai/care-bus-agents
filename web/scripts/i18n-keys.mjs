#!/usr/bin/env node
// Compares a locale catalog with the English source fragments: every key must exist, and no locale
// may carry a key the source does not. Usage: node scripts/i18n-keys.mjs <lang>
import { readdirSync, readFileSync } from 'node:fs';
import { join } from 'node:path';

const lang = process.argv[2];
if (!lang) {
	console.error('usage: node scripts/i18n-keys.mjs <language code>');
	process.exit(2);
}

const KEY = /^\t'((?:[^'\\]|\\.)+)':/gm;
const keysOf = (text) => new Set([...text.matchAll(KEY)].map((m) => m[1]));
const read = (p) => readFileSync(p, 'utf8');

const enDir = 'src/lib/i18n/en';
const enKeys = new Set();
for (const file of readdirSync(enDir)) {
	if (file === 'index.ts' || !file.endsWith('.ts')) continue;
	for (const key of keysOf(read(join(enDir, file)))) enKeys.add(key);
}

const localePath = join('src/lib/i18n/locales', `${lang}.ts`);
let localeKeys;
try {
	localeKeys = keysOf(read(localePath));
} catch {
	console.error(`cannot read ${localePath}`);
	process.exit(2);
}

const missing = [...enKeys].filter((k) => !localeKeys.has(k));
const extra = [...localeKeys].filter((k) => !enKeys.has(k));
console.log(`${lang}: source ${enKeys.size} keys, locale ${localeKeys.size} keys`);
console.log(`  missing ${missing.length}${missing.length ? `: ${missing.slice(0, 40).join(', ')}` : ''}`);
console.log(`  extra ${extra.length}${extra.length ? `: ${extra.slice(0, 40).join(', ')}` : ''}`);
process.exit(missing.length || extra.length ? 1 : 0);

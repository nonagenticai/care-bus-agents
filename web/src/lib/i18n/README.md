# Admin/console i18n

The Admin/operator UI follows the tenant's language (`GET /api/tenant/settings`), resolved at
bootstrap and on a super_admin tenant switch before `app.ready`; null or an unknown code is English.
The shell sets `<html lang>`/`dir` (`ar`/`he` are RTL).

## Catalog

- `en/` holds the English source, one fragment per extraction slice (`common`, `shell`, `admin`,
  `knowledge`, `jobs`, `ontology`, `console`). `en/index.ts` merges them; `AdminKey` is
  `keyof typeof en`. A slice adds its keys to its own fragment only.
- `locales/<lang>.ts` holds a COMPLETE catalog typed `Record<AdminKey, string>` (compile-enforced).
  `LOCALES` is `Record<Language, Record<AdminKey, string>>`; `tIn` still falls back to English as a
  safety net. The catalogue test asserts every key in every language and equal placeholder sets.
- Keys are flat and namespaced by slice: `common.*`, `shell.*`, `nav.*`, `admin.*`,
  `knowledge.*`, `jobs.*`, `ontology.*`, `console.*`.

## In a component

```svelte
<script lang="ts">
	import { t } from '$lib/i18n/locale.svelte';
</script>

<h1>{t('admin.tenant.title')}</h1>
<span>{t('admin.tenant.current', { language: 'Polski' })}</span>
```

- `t(key, vars?)` reads the reactive locale: a template that calls it re-renders when the tenant
  language changes. `tIn(language, key, vars?)` is the pure form for tests.
- Placeholders are `{name}` in the template and substituted by `t` in one pass; a value that
  contains braces is inserted verbatim. Never put a Svelte expression inside the string — split
  rich markup into separate elements/keys.
- The English text must stay byte-identical to the literal it replaces (e.g. `Loading…`, `'`).
- Translate UI labels only. Data such as case text, customer names, job labels and API enum codes
  passes through unchanged; on a container that renders server/user text add `dir="auto"`.
- Variable-built labels (status maps, run kinds, audit labels): map the value to a key and call
  `t` at render; an unknown value passes through raw.

## Tests

- `node scripts/i18n-keys.mjs <lang>` compares a locale with the English source: a complete
  locale has 0 missing and 0 extra keys.
- `web/tests/unit/i18n.test.ts`: normalization, fallback, placeholder parity, RTL and the
  complete-key-set check.
- `web/tests/e2e/i18n.spec.ts`: the shell in pl/ar/en and the super_admin tenant switch.
- Existing e2e specs must stay green in English (the mock's tenant settings default to null).

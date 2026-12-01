import { enAdmin } from './admin';
import { enCommon } from './common';
import { enConsole } from './console';
import { enJobs } from './jobs';
import { enJobsContent } from './jobs_content';
import { enKnowledge } from './knowledge';
import { enOntology } from './ontology';
import { enShell } from './shell';

/**
 * The English source catalog: every key the Admin/console UI uses. The fragments are filled by
 * the extraction slices, one file per slice, so two slices never edit the same file.
 */
export const en = {
	...enCommon,
	...enShell,
	...enAdmin,
	...enKnowledge,
	...enJobs,
	...enJobsContent,
	...enOntology,
	...enConsole,
} as const;

export type AdminKey = keyof typeof en;

/** One message's forms, keyed by CLDR plural category (`one`, `few`, `many`, `other`, …). */
export type PluralForms = Partial<Record<Intl.LDMLPluralRule, string>>;
export type Message = string | PluralForms;

/** Keys whose English value is a plural family: render them with `tp`/`tpIn`, never `t`/`tIn`. */
export type PluralKey = {
	[K in AdminKey]: (typeof en)[K] extends PluralForms ? K : never;
}[AdminKey];

/** Every key that renders as a single string. */
export type StringKey = Exclude<AdminKey, PluralKey>;

/**
 * A locale catalog: a string exactly where English has one, plural forms exactly where English has
 * a family. Missing keys do not compile; a family missing one of its language's CLDR categories is
 * caught by the catalog test (`Intl.PluralRules(lang).resolvedOptions().pluralCategories`).
 */
export type LocaleCatalog = {
	[K in AdminKey]: (typeof en)[K] extends PluralForms ? PluralForms : string;
};

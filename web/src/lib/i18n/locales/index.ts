import type { Language } from '$lib/languages';
import { en, type AdminKey } from '../en';
import { ar } from './ar';
import { de } from './de';
import { es } from './es';
import { fr } from './fr';
import { he } from './he';
import { nl } from './nl';
import { pl } from './pl';

/**
 * Every supported locale. A locale may be partial while translations are in flight; `tIn`
 * falls back to `en` for a missing key. The catalogue test requires a complete set.
 */
export const LOCALES: Record<Language, Partial<Record<AdminKey, string>>> = {
	ar,
	de,
	en,
	es,
	fr,
	he,
	nl,
	pl,
};

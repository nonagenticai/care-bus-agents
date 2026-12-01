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
 * Every supported locale, complete: each translates every English key (compile-enforced per
 * locale). `tIn` still falls back to `en` as a safety net.
 */
export const LOCALES: Record<Language, Record<AdminKey, string>> = {
	ar,
	de,
	en,
	es,
	fr,
	he,
	nl,
	pl,
};

/**
 * Admin top-level pages (dashboard, audit, jobs, onboarding, providers, tenant, users, the
 * not-found page). Filled by the admin-i18n extraction slices.
 */
export const enAdmin = {
	'admin.tenant.title': 'Tenant settings',
	'admin.tenant.intro':
		"The language care-bus answers customers in when a job does not set its own. A job's own language still wins.",
	'admin.tenant.language_card': 'Language',
	'admin.tenant.language_label': 'Tenant language',
	'admin.tenant.needs_admin': 'Needs the tenant_admin role',
	'admin.tenant.no_default': 'No default (English)',
	'admin.tenant.applies': 'Applies to every job that does not set its own language. English when unset.',
	'admin.tenant.current': 'Current default: {language}',
	'admin.tenant.english_unset': 'English (no default set)',
	'admin.tenant.saving': 'Saving…',
	'admin.tenant.saved': 'Tenant language saved.',
} as const;

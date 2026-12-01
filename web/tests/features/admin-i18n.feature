# Delivery item: carebus-admin-i18n
#
# As a tenant administrator whose tenant language is not English,
# I want the Admin and operator console UI in my tenant's language (8 supported, RTL for ar/he),
# so that I can operate care-bus without switching to English.
#
# The tenant language comes from GET /api/tenant/settings; it is read at bootstrap and on a
# super_admin tenant switch before app.ready. Null, unknown or a failed read means English.

Feature: The Admin and operator UI follows the tenant's language

  @verify=i18n::catalog-complete
  # Verify: web/tests/unit/i18n.test.ts + node web/scripts/i18n-keys.mjs <lang>
  Scenario: Every catalog key exists in every language
    Given the English catalog is the key source
    When the typed catalogs compile and the catalog test runs
    Then every language has every key, placeholders match, and no value is empty

  @verify=i18n::polish-tenant
  # Verify: web/tests/e2e/i18n.spec.ts (the Polish tenant tests)
  Scenario: A Polish tenant sees Polish admin chrome and pages
    Given a tenant whose language is pl
    When the operator opens the shell and a page of each route group
    Then nav, topbar, titles, tabs, buttons, labels and empty states render Polish

  @verify=i18n::rtl-arabic
  # Verify: web/tests/e2e/i18n.spec.ts (the Arabic tenant test)
  Scenario: An Arabic tenant gets a right-to-left layout
    Given a tenant whose language is ar
    When the operator opens the admin at 1440 and 390
    Then html dir is rtl, the text is Arabic, and there is no horizontal overflow

  @verify=i18n::english-default
  # Verify: web/tests/e2e/i18n.spec.ts (the English-default test) + npx playwright test (the whole suite)
  Scenario: English stays the default and the existing suite is unchanged
    Given no tenant language (or en)
    When the full e2e suite runs
    Then every existing assertion passes and the UI is identical English

  @verify=i18n::live-tenant-switch
  # Verify: web/tests/live/admin-i18n.spec.ts (fr-test demo tenant; runs post-merge)
  Scenario: The live demo tenant switches pl, then ar, then back to en
    Given the fr-test demo tenant
    When a super_admin saves the tenant language in Admin > Tenant settings
    Then the admin UI follows immediately and is restored to en afterwards

  @verify=i18n::no-unwrapped-literals
  # Verify: web/tests/unit/i18n-scan.test.ts
  Scenario: No admin screen text bypasses the catalog
    Given the admin, console and shared UI sources
    When the source-scan test runs with its reviewed allowlist
    Then every user-visible literal is a catalog lookup

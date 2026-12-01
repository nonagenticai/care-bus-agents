# Delivery item: carebus-i18n-plurals
#
# As a tenant operator whose UI language is not English,
# I want counts and language names rendered with my language's grammar,
# so that the console reads naturally instead of showing English "(s)" hacks,
# English language names, or one Polish form for every number.

Feature: Counts and language names follow the tenant's language

  @verify=i18n-plurals::catalog
  Scenario: every plural family carries its locale's forms
    Given the English catalog declares the count-bearing families as plural objects
    When a locale is loaded
    Then every family has a form for each CLDR plural category Intl.PluralRules reports for that locale
    And every form has the same placeholder set as the English other form
    # Verify: web/tests/unit/i18n.test.ts

  @verify=i18n-plurals::no-hacks
  Scenario: no manual plural hack remains
    Given the English and translated catalogs
    When the catalog lint runs
    Then no value contains "(s)" or "(es)"
    And no plain string has a count placeholder directly governing a word outside the reviewed label allowlist
    # Verify: web/tests/unit/i18n.test.ts

  @verify=i18n-plurals::selection
  Scenario: the selected form follows the number
    Given a Polish tenant and an Arabic tenant
    When 1, 2 and 5 documents render in Polish
    Then the one, few and many forms render respectively
    And Arabic renders its zero, two and many forms for 0, 2 and 11
    # Verify: web/tests/unit/i18n.test.ts

  @verify=i18n-plurals::language-names
  Scenario: language pickers name languages in the UI language
    Given a tenant whose language is pl
    When the operator opens the tenant picker and a job settings picker
    Then every option name is Polish
    And the stored value is still the language code
    # Verify: web/tests/e2e/i18n.spec.ts + web/tests/unit/i18n.test.ts

  @verify=i18n-plurals::english-default
  Scenario: English stays the default and the existing suite is unchanged
    Given a tenant with no language
    When the full e2e suite runs
    Then every existing assertion passes and English remains the default UI language
    # Verify: web/tests/e2e/i18n.spec.ts

  @verify=i18n-plurals::live
  Scenario: the live demo tenant follows pl, ar and back to en
    Given the fr-test demo tenant
    When the operator switches it to pl, then ar, then clears it
    Then picker names follow the UI language, no "(s)" hack is visible, and en returns
    # Verify: web/tests/live/admin-i18n.spec.ts

  @verify=i18n-plurals::two-counts
  Scenario: the console trace note renders both counts in the locale's forms
    Given a console whose trace dropped older events
    When the trace note renders in Polish, Arabic or Hebrew
    Then the shown count and the hidden count each select their own plural form
    And the English rendering is byte-identical to "Showing the last 300 events per bus; 50 older not shown"
    # Verify: web/tests/unit/i18n.test.ts + web/tests/e2e/frontend-review.spec.ts

  @verify=i18n-plurals::embedded-count
  Scenario: the source-deleted message is one plural family
    Given a source deletion that kept 1 document and one that kept 3
    When deleteMessage renders in a locale with more than two plural categories
    Then each count selects its own form and no pre-rendered phrase is embedded
    # Verify: web/tests/unit/i18n.test.ts

  @verify=i18n-plurals::rule-general
  Scenario: the lint governs every count-bearing placeholder, not just {count}
    Given the English catalog and the reviewed placeholder set {count, shown, hidden, total, documents, chunks, tokens, rows, remaining, steps, seconds}
    When the catalog lint runs
    Then every placeholder followed by a word is a plural family, or is allowlisted with a written reason
    # Verify: web/tests/unit/i18n.test.ts

  @verify=i18n-plurals::all-locales
  Scenario: every picker names languages in all 8 UI languages
    Given a tenant in each of ar, de, en, es, fr, he, nl, pl
    When the admin tenant picker renders
    Then every option is non-empty and the locale's own name is its endonym
    And ar and he set dir=rtl on the document
    # Verify: web/tests/e2e/i18n.spec.ts

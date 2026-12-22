-- 0045: post-cutover contract drop for the legacy provider tables (issue #143).
--
-- 0044 expanded tenant_service_endpoint and backfilled it from llm_providers/llm_provider_uses. The
-- application no longer reads or writes any of the four legacy relations: llm_providers,
-- llm_provider_uses, tenant_llm_settings and platform_llm_default. Drop them now. DROP TABLE removes
-- each table's indexes, constraints, RLS policies and grants with it; no CASCADE, so an unexpected
-- dependency (view/function/trigger/FK) fails loudly instead of being silently dropped.
--
-- Dependency check at authoring: no view, function, trigger or foreign key outside these four tables
-- references them. Their only cross-table FK is llm_provider_uses.provider_id ->
-- llm_providers(tenant_id, id), so the child is dropped first.
--
-- secret_enc decision (retained, not dropped): tenant_service_endpoint.secret_enc and its legacy
-- CAREBUS_SOURCE_KEY reader (carebus::provider_secret::open, reached through
-- services::open_row_token) stay. Rows backfilled by 0044 may hold only the pre-0031 legacy envelope
-- (0044 copied secret_enc verbatim, and SQL cannot re-seal it under PROVIDER_SECRET_KEYS); dropping
-- the column or its reader would make those live credentials unopenable. New writes store the v2
-- secret_sealed form and clear secret_enc on a token replacement (services::set), so a retained
-- legacy row keeps opening until re-sealed.
--
-- tenant_service_endpoint, its tenant_isolation RLS policy and its carebus_app grants are unchanged.

DROP TABLE IF EXISTS llm_provider_uses;
DROP TABLE IF EXISTS llm_providers;
DROP TABLE IF EXISTS tenant_llm_settings;
DROP TABLE IF EXISTS platform_llm_default;

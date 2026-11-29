-- Language follow-ups (2026-11-29), slice 1: one answer language per tenant, the fallback for a job that
-- sets no `language` of its own. A job's base or override `language` still wins (routes::settings::view);
-- this table only fills the gap after both are resolved. No row, and a NULL `language`, both read as "no
-- tenant default" (English, via carebus::language::normalise at every consumer).
--
-- A table of its own, not a column of `tenant_llm_settings`: that table is the researcher's external-model
-- switch, not the tenant's assistant configuration, and a boolean cannot express "cleared". `updated_at` /
-- `updated_by` keep the audit shape every tenant-level setting has.
--
-- The CHECK closes the column to the eight answer languages (carebus::language::codes(); the signup drift
-- test keeps that list equal to SIGNUP_LOCALES). NULL is the explicit "no default", so a clear keeps the row
-- and the audit trail instead of deleting it.
--
-- RLS exactly as 0015/0023: tenant-level only (no job_id: the default is the tenant's, shared by its jobs).
-- Grants come from 0007's default privileges.
CREATE TABLE tenant_settings (
    tenant_id  uuid PRIMARY KEY DEFAULT app_current_tenant() REFERENCES tenants (id),
    language   text CHECK (language IS NULL OR language IN ('ar','de','en','es','fr','he','nl','pl')),
    updated_at timestamptz NOT NULL DEFAULT now(),
    updated_by text NOT NULL
);

ALTER TABLE tenant_settings ENABLE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON tenant_settings FOR ALL
    USING (tenant_id = app_current_tenant()) WITH CHECK (tenant_id = app_current_tenant());

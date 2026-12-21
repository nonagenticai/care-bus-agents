-- 0044: tenant-owned service endpoints (tenant-services contract v1).
--
-- One row per (tenant, canonical service key) for every model and service the tenant uses. The
-- credential is sealed under PROVIDER_SECRET_KEYS in the `v2:` keyring form (crate::provider_keyring),
-- write-only; `secret_enc` carries the legacy CAREBUS_SOURCE_KEY envelope only for rows backfilled
-- from llm_providers, so a pre-0044 credential keeps opening.
--
-- `secret_id` is the AAD row identity: new rows get a random uuid, backfilled rows keep the old
-- provider id, so `<tenant>:llm_key:<secret_id>` opens the original sealed blob without re-sealing.
--
-- Expand-only: llm_providers, llm_provider_uses, tenant_llm_settings and platform_llm_default stay
-- in place (the platform default is no longer read or written by the application) until the later
-- contract step that drops them.

CREATE TABLE tenant_service_endpoint (
    tenant_id         uuid NOT NULL DEFAULT app_current_tenant() REFERENCES tenants (id),
    service           text NOT NULL CHECK (service IN (
                          'llm_small', 'llm_medium', 'llm_large', 'decision_model',
                          'embedding', 'reranker', 'vlm', 'ocr', 'asr', 'tts',
                          'image_gen', 'video_gen', 'unlimited_svg', 'jeveration',
                          'docling', 'strata_rag', 'strata_ingest')),
    destination_url   text CHECK (destination_url IS NULL
                          OR length(btrim(destination_url)) BETWEEN 1 AND 2048),
    provider          text CHECK (provider IS NULL
                          OR length(btrim(provider)) BETWEEN 1 AND 120),
    api_format        text CHECK (api_format IS NULL
                          OR length(btrim(api_format)) BETWEEN 1 AND 64),
    model             text CHECK (model IS NULL
                          OR length(btrim(model)) BETWEEN 1 AND 200),
    settings          jsonb NOT NULL DEFAULT '{}'::jsonb
                      CHECK (jsonb_typeof(settings) = 'object'),
    secret_sealed     text,
    secret_fpr        text,
    secret_updated_at timestamptz,
    secret_enc        text,
    secret_id         uuid NOT NULL,
    version           bigint NOT NULL DEFAULT 0,
    updated_at        timestamptz NOT NULL DEFAULT now(),
    updated_by        text NOT NULL,
    PRIMARY KEY (tenant_id, service),
    CONSTRAINT tenant_service_endpoint_secret_check CHECK (
        (secret_sealed IS NULL OR secret_sealed LIKE 'v2:%')
        AND (secret_sealed IS NULL) = (secret_fpr IS NULL)
        AND (secret_sealed IS NULL) = (secret_updated_at IS NULL))
);

ALTER TABLE tenant_service_endpoint ENABLE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON tenant_service_endpoint FOR ALL
    USING (tenant_id = app_current_tenant())
    WITH CHECK (tenant_id = app_current_tenant());

GRANT SELECT, INSERT, UPDATE, DELETE ON tenant_service_endpoint TO carebus_app;

-- Backfill the four model tiers from the old provider rows and uses. The migration owner bypasses
-- RLS on its own tables (0015 does not FORCE), so the source rows are visible with no tenant GUC.
-- A provider bound to two uses produces two rows sharing secret_id (the provider id): the sealed
-- blob opens for both because the AAD names the tenant and the provider id, not the service.
INSERT INTO tenant_service_endpoint
    (tenant_id, service, destination_url, provider, api_format, model, settings,
     secret_sealed, secret_fpr, secret_updated_at, secret_enc, secret_id, version,
     updated_at, updated_by)
SELECT u.tenant_id,
       CASE u."use"
           WHEN 'qualify'        THEN 'llm_small'
           WHEN 'research'       THEN 'llm_medium'
           WHEN 'research_write' THEN 'llm_large'
           WHEN 'gates'          THEN 'decision_model'
       END,
       p.base_url,
       p.name,
       CASE p.kind WHEN 'laya' THEN 'systemone_jev' ELSE 'openai_chat' END,
       u.model,
       '{}'::jsonb,
       p.secret_sealed,
       p.secret_fpr,
       p.secret_updated_at,
       p.secret_enc,
       p.id,
       p.version,
       GREATEST(u.updated_at, p.updated_at),
       u.updated_by
  FROM llm_provider_uses u
  JOIN llm_providers p ON p.tenant_id = u.tenant_id AND p.id = u.provider_id
 WHERE u."use" IN ('qualify', 'research', 'research_write', 'gates')
   AND p.deleted_at IS NULL
ON CONFLICT (tenant_id, service) DO NOTHING;

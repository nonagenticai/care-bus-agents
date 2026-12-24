-- 0046: durable slot-sync outbox, last-pushed state and drift (issue #183, tenant-services v1).
--
-- Saving, clearing or deleting one of the six slot-synced `tenant_service_endpoint` rows
-- (`embedding`, `reranker`, `llm_medium`, `ocr`, `vlm`, `asr`) enqueues one active
-- `slot_sync_outbox` row through the trigger below (the conveyor 0235 pattern). The drainer pushes
-- the owner's full provider set and marks the row `succeeded`, or `failed` with attempts, a
-- bounded error (never a token) and a backoff. One active (non-succeeded) row per (tenant,
-- service): a save before the drainer runs folds into it and bumps `revision`, so a concurrent
-- drain cannot mark stale work succeeded.
--
-- `slot_sync_state` remembers the slots last pushed to each owner, so a row that is skipped and
-- was never pushed costs no provider PUT, while a previously pushed registration that is now
-- skipped/deleted still sends the empty full set that clears it.
--
-- `slot_sync_drift` records strata's current provider capabilities that differ from the tenant's
-- local rows (source/base_url/model/dialect); the reconcile pass enqueues the repair in the
-- outbox and deletes the drift row once the slot is aligned or skipped. `slot_sync_reconcile`
-- is the reconcile rotation cursor (least recently reconciled tenants are visited first) and
-- `slot_sync_lease` is the per-tenant drain lease (one drainer per tenant; no transaction or row
-- lock is held across the provider HTTP call). Five tenant-scoped tables under RLS like every
-- table with a tenant_id. Expand-only: no existing relation changes.

CREATE TABLE slot_sync_outbox (
    id              bigserial PRIMARY KEY,
    tenant_id       uuid NOT NULL DEFAULT app_current_tenant() REFERENCES tenants (id) ON DELETE CASCADE,
    service         text NOT NULL CHECK (service IN (
                        'embedding', 'reranker', 'llm_medium', 'ocr', 'vlm', 'asr')),
    status          text NOT NULL DEFAULT 'pending'
                    CHECK (status IN ('pending', 'running', 'succeeded', 'failed')),
    attempts        integer NOT NULL DEFAULT 0 CHECK (attempts >= 0),
    next_attempt_at timestamptz NOT NULL DEFAULT now(),
    last_error      text CHECK (last_error IS NULL OR char_length(last_error) <= 500),
    force_push      boolean NOT NULL DEFAULT false,
    revision        bigint NOT NULL DEFAULT 1 CHECK (revision >= 1),
    created_at      timestamptz NOT NULL DEFAULT now(),
    updated_at      timestamptz NOT NULL DEFAULT now()
);

-- One active update per (tenant, service): pending, running and failed fold into one row until
-- succeeded.
CREATE UNIQUE INDEX slot_sync_outbox_active_idx
    ON slot_sync_outbox (tenant_id, service)
    WHERE status <> 'succeeded';
CREATE INDEX slot_sync_outbox_due_idx
    ON slot_sync_outbox (tenant_id, next_attempt_at)
    WHERE status <> 'succeeded';

-- Sequence usage is needed for the serial outbox id; the five tables get their RLS policy and
-- carebus_app CRUD grant from the uniform loop below.
GRANT USAGE, SELECT ON SEQUENCE slot_sync_outbox_id_seq TO carebus_app;

CREATE TABLE slot_sync_state (
    tenant_id uuid NOT NULL DEFAULT app_current_tenant() REFERENCES tenants (id) ON DELETE CASCADE,
    service   text NOT NULL CHECK (service IN (
                  'embedding', 'reranker', 'llm_medium', 'ocr', 'vlm', 'asr')),
    base_url  text NOT NULL,
    dialect   text NOT NULL,
    model     text NOT NULL,
    pushed_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, service)
);

CREATE TABLE slot_sync_drift (
    tenant_id   uuid NOT NULL DEFAULT app_current_tenant() REFERENCES tenants (id) ON DELETE CASCADE,
    service     text NOT NULL CHECK (service IN (
                    'embedding', 'reranker', 'llm_medium', 'ocr', 'vlm', 'asr')),
    owner       text NOT NULL CHECK (owner IN ('strata_rag', 'strata_ingest')),
    slot        text NOT NULL,
    expected    jsonb NOT NULL DEFAULT '{}'::jsonb CHECK (jsonb_typeof(expected) = 'object'),
    observed    jsonb NOT NULL DEFAULT '{}'::jsonb CHECK (jsonb_typeof(observed) = 'object'),
    detected_at timestamptz NOT NULL DEFAULT now(),
    updated_at  timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, service)
);

-- The reconcile pass's per-tenant rotation cursor: least-recently-reconciled tenants are visited
-- first, so a bounded batch visits every tenant eventually (not only the first p_limit by id).
CREATE TABLE slot_sync_reconcile (
    tenant_id          uuid PRIMARY KEY DEFAULT app_current_tenant() REFERENCES tenants (id) ON DELETE CASCADE,
    last_reconciled_at timestamptz NOT NULL DEFAULT now()
);

-- Per-tenant drain lease: one drainer per tenant at a time (across replicas). Claimed in a short
-- transaction, renewed per claimed row, released at the end; rows of a crashed drainer become
-- claimable again when the lease expires. No transaction or row lock is held across HTTP.
CREATE TABLE slot_sync_lease (
    tenant_id   uuid PRIMARY KEY DEFAULT app_current_tenant() REFERENCES tenants (id) ON DELETE CASCADE,
    owner       uuid NOT NULL,
    lease_until timestamptz NOT NULL DEFAULT now()
);

-- Tenant isolation is identical for all five slot-sync tables: RLS on, one FOR ALL policy keyed on
-- `tenant_id`, and CRUD granted to carebus_app. One loop keeps the five definitions aligned.
DO $$
DECLARE
    tbl text;
BEGIN
    FOREACH tbl IN ARRAY ARRAY[
        'slot_sync_outbox',
        'slot_sync_state',
        'slot_sync_drift',
        'slot_sync_reconcile',
        'slot_sync_lease'
    ] LOOP
        EXECUTE format('ALTER TABLE %I ENABLE ROW LEVEL SECURITY', tbl);
        EXECUTE format(
            'CREATE POLICY tenant_isolation ON %I FOR ALL USING (tenant_id = app_current_tenant()) WITH CHECK (tenant_id = app_current_tenant())',
            tbl
        );
        EXECUTE format('GRANT SELECT, INSERT, UPDATE, DELETE ON %I TO carebus_app', tbl);
    END LOOP;
END $$;

-- Enqueue one active outbox row whenever a slot-synced endpoint row changes. SECURITY DEFINER so
-- migrations/backfills running as the owner with no tenant GUC still enqueue the row derived from
-- the endpoint row (the owner bypasses RLS on its own tables).
CREATE FUNCTION slot_sync_enqueue_endpoint() RETURNS trigger
    LANGUAGE plpgsql
    SECURITY DEFINER
    SET search_path = pg_catalog, public
AS $$
DECLARE
    v_tenant  uuid;
    v_service text;
BEGIN
    IF TG_OP = 'DELETE' THEN
        v_tenant := OLD.tenant_id;
        v_service := OLD.service;
    ELSE
        v_tenant := NEW.tenant_id;
        v_service := NEW.service;
    END IF;
    IF v_service IN ('embedding', 'reranker', 'llm_medium', 'ocr', 'vlm', 'asr') THEN
        INSERT INTO slot_sync_outbox (tenant_id, service)
        VALUES (v_tenant, v_service)
        ON CONFLICT (tenant_id, service) WHERE status <> 'succeeded'
        DO UPDATE SET status = 'pending', next_attempt_at = now(),
                      revision = slot_sync_outbox.revision + 1,
                      updated_at = now();
    END IF;
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    RETURN NEW;
END;
$$;

CREATE TRIGGER tenant_service_endpoint_slot_sync
AFTER INSERT OR UPDATE OR DELETE ON tenant_service_endpoint
FOR EACH ROW EXECUTE FUNCTION slot_sync_enqueue_endpoint();

-- The bounded read across tenants, shared by both passes: with `p_due` false, reconcile's
-- candidate tenants (a slot-synced endpoint row, a drift record or an active outbox row), ordered
-- by the reconcile rotation cursor (never reconciled first, then least recently reconciled, then
-- id), so every tenant is eventually visited even when more than p_limit hold slot rows; with
-- `p_due` true, the drainer tick's tenants with an active outbox row due now. Only ids leave; the
-- per-tenant work runs inside that tenant's own context.
CREATE FUNCTION carebus_slot_sync_tenants(p_limit integer, p_due boolean)
    RETURNS TABLE (id uuid)
    LANGUAGE plpgsql STABLE SECURITY DEFINER
    SET search_path TO public, pg_temp
    AS $$
    BEGIN
        IF p_due THEN
            RETURN QUERY
                SELECT DISTINCT tenant_id AS id FROM slot_sync_outbox
                 WHERE status <> 'succeeded' AND next_attempt_at <= now()
                 ORDER BY id
                 LIMIT greatest(p_limit, 0);
        ELSE
            RETURN QUERY
                SELECT x.tenant_id AS id
                  FROM (
                    SELECT tenant_id FROM tenant_service_endpoint
                     WHERE service IN ('embedding', 'reranker', 'llm_medium', 'ocr', 'vlm', 'asr')
                    UNION
                    SELECT tenant_id FROM slot_sync_drift
                    UNION
                    SELECT tenant_id FROM slot_sync_outbox WHERE status <> 'succeeded'
                ) x
                  LEFT JOIN slot_sync_reconcile r ON r.tenant_id = x.tenant_id
                 ORDER BY r.last_reconciled_at NULLS FIRST, x.tenant_id
                 LIMIT greatest(p_limit, 0);
        END IF;
    END;
    $$;

REVOKE ALL PRIVILEGES ON FUNCTION carebus_slot_sync_tenants(integer, boolean) FROM PUBLIC;
GRANT ALL PRIVILEGES ON FUNCTION carebus_slot_sync_tenants(integer, boolean) TO carebus_app;

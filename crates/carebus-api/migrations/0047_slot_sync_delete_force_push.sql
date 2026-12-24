-- 0047: a slot-row DELETE always forces a provider push (issue #189, P2).
--
-- The 0046 trigger enqueued a slot-sync outbox row on INSERT/UPDATE/DELETE, but a DELETE without a
-- prior `slot_sync_state` row and an empty provider set was silently dropped by the drainer (it
-- only pushed an empty set when a previous push state existed). A slot deleted before it was ever
-- pushed must still send the empty full-set PUT so strata clears any slot it holds. A DELETE now
-- marks the outbox row `force_push = true` on both the insert and the conflict-update paths; an
-- existing pending force flag is preserved when a later save folds into the same active row.
-- Replace-only: the trigger and all tables are unchanged.

CREATE OR REPLACE FUNCTION slot_sync_enqueue_endpoint() RETURNS trigger
    LANGUAGE plpgsql
    SECURITY DEFINER
    SET search_path = pg_catalog, public
AS $$
DECLARE
    v_tenant  uuid;
    v_service text;
    v_force   boolean;
BEGIN
    IF TG_OP = 'DELETE' THEN
        v_tenant := OLD.tenant_id;
        v_service := OLD.service;
        v_force := true;
    ELSE
        v_tenant := NEW.tenant_id;
        v_service := NEW.service;
        v_force := false;
    END IF;
    IF v_service IN ('embedding', 'reranker', 'llm_medium', 'ocr', 'vlm', 'asr') THEN
        INSERT INTO slot_sync_outbox (tenant_id, service, force_push)
        VALUES (v_tenant, v_service, v_force)
        ON CONFLICT (tenant_id, service) WHERE status <> 'succeeded'
        DO UPDATE SET status = 'pending', next_attempt_at = now(),
                      force_push = slot_sync_outbox.force_push OR EXCLUDED.force_push,
                      revision = slot_sync_outbox.revision + 1,
                      updated_at = now();
    END IF;
    IF TG_OP = 'DELETE' THEN
        RETURN OLD;
    END IF;
    RETURN NEW;
END;
$$;

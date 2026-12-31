-- Telegram webhook replay dedupe (tg-report 1650 §2.4): one row per accepted `update_id` in the bot's tenant
-- scope, persisted BEFORE the webhook acknowledges (crate::routes::telegram). Telegram redelivers an unanswered
-- update and replays pending ones after a restart; the primary key is what keeps one update to one turn.
--
-- Tenant-level like 0041 `tenant_settings`: one Telegram bot config serves one tenant; no job_id.
-- RLS exactly as 0041. Grants come from 0007's default privileges (`carebus_app` SELECT/INSERT/UPDATE/DELETE).
CREATE TABLE telegram_updates (
    tenant_id   uuid NOT NULL DEFAULT app_current_tenant() REFERENCES tenants (id),
    update_id   bigint NOT NULL,
    received_at timestamptz NOT NULL DEFAULT now(),
    PRIMARY KEY (tenant_id, update_id)
);
CREATE INDEX telegram_updates_received ON telegram_updates (received_at);

ALTER TABLE telegram_updates ENABLE ROW LEVEL SECURITY;
CREATE POLICY tenant_isolation ON telegram_updates FOR ALL
    USING (tenant_id = app_current_tenant()) WITH CHECK (tenant_id = app_current_tenant());

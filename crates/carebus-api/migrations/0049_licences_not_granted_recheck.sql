-- A refusal by licences is not final: a plan can be added later. Until now a tenant whose needed app (strata-rag,
-- strata-ingest, mcp) was refused was settled `ok` and never asked again. Give those rows the state the code now writes
-- (crate::signup::provisioning `NOT_GRANTED`): the reconcile row is due again in an
-- hour (an old pod still running during the rollout would settle it as before), and the signup step is `skipped` with a
-- code the super_admin Retry picks up. Forward-only; nothing is granted or revoked here.
UPDATE tenant_bundle_reconcile
   SET status = 'pending', attempts = 0, next_attempt_at = now() + interval '1 hour', updated_at = now()
 WHERE status = 'ok'
   AND message ~ '^not granted by licences: (.*, )?(strata-rag|strata-ingest|mcp): ';

UPDATE signup_provisioning_steps
   SET status = 'skipped', code = 'licences_not_granted',
       message = left('not granted by licences: '
                      || (SELECT string_agg(r, ', ') FROM jsonb_array_elements_text(data -> 'not_granted') r), 400),
       updated_at = now()
 WHERE step = 'licences_tenant' AND status = 'ok'
   AND jsonb_typeof(data -> 'not_granted') = 'array'
   AND EXISTS (SELECT 1 FROM jsonb_array_elements_text(data -> 'not_granted') r
                WHERE split_part(r, ':', 1) IN ('strata-rag', 'strata-ingest', 'mcp'));

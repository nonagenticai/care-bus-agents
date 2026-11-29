-- 0039 seeded the shop demo's starters and demo customer into every customer_care_agent job. Demo
-- content belongs to exactly one demo tenant's own settings rows (owner 2026-11-29), never to the base
-- every job and future signup inherits, so this removes what 0039 wrote.
--
-- Removal only: no value is inserted here. The demo tenant's starters and demo_customer are written
-- later through PUT /api/jobs/{job}/settings (the tenant's settings_override), which this does not touch.
-- 0039 stays in the tree because production applied it; deleting an applied migration breaks startup.
UPDATE jobs
   SET settings = settings - 'starters' - 'demo_customer',
       updated_at = now()
 WHERE settings ? 'starters' OR settings ? 'demo_customer';

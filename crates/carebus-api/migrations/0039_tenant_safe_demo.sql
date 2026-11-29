-- The live console's demo content is job configuration, never code (owner 2026-11-29: no sample-shop
-- prompts or demo customer on the nonagentic.ai website tenant). The bootstrap job's settings are what a
-- new workspace adopts (0021 `carebus_adopt_base_release`, while its jobs.settings is still '{}'), so
-- seeding the bootstrap row also seeds every future workspace; the UPDATE also covers jobs that already
-- exist. Only `customer_care_agent` jobs get them: a differently keyed job (the website's `website_chat`)
-- carries no demo content and its console opens a visitor conversation instead.
--
-- Guarded by key presence in the settings object, so re-running a migration never overwrites a value the
-- tenant or a later seed set.
UPDATE jobs
   SET settings = settings || jsonb_build_object('demo_customer', 'C-10482'),
       updated_at = now()
 WHERE key = 'customer_care_agent'
   AND NOT settings ? 'demo_customer';

UPDATE jobs
   SET settings = settings || jsonb_build_object(
           'starters',
           E'Where is my airfryer?\nI want to return my headphones\nI think I was charged twice\nMy drill stopped working\nHow long does a refund take?'
       ),
       updated_at = now()
 WHERE key = 'customer_care_agent'
   AND NOT settings ? 'starters';

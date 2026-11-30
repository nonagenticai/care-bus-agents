-- Language follow-ups (2026-11-29), slice 4: a research run keeps the answer language it was created
-- with. The runner's system prompt and every write-turn nudge follow the code recorded here, never the
-- job's current setting: a tenant that changes its language while a run is queued must not rewrite the
-- answer that run was asked for. Stored report text is never rewritten; this column only says which
-- language a run was generated in.
--
-- No backfill. A row written before this column has NULL, which means "not recorded", not a language:
-- the runner reads it as the legacy behaviour and resolves the job's effective language at claim time
-- (routes::research stores the effective language for every new run, including English).
--
-- The CHECK closes the column to the eight answer languages, the same closed set as 0041
-- (carebus::language::codes()); values are stored normalised, so only these exact codes are written.
ALTER TABLE research_runs
    ADD COLUMN language text CHECK (language IS NULL OR language IN ('ar','de','en','es','fr','he','nl','pl'));

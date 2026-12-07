-- Uploaded images are also stored in conveyor at upload time (conveyor `documents.create`), so the research
-- agent can vectorise one into an SVG (`drawing_vectorise`). There is no route in care-bus or strata that
-- returns the uploaded bytes again, so the upload is the only moment they are in hand.
--
-- The ids are the conveyor documents created for this run's image parts, in upload order; `{}` when the
-- source is not a file source, the tenant is not licenced, conveyor is unconfigured, or the document was
-- refused (the upload is never failed for it). A part over conveyor's 10 MiB cap is not stored and has no id.
-- The agent names one in `drawing_vectorise`; the run JSON carries the list to staff.
ALTER TABLE source_runs
    ADD COLUMN conveyor_document_ids text[] NOT NULL DEFAULT '{}';

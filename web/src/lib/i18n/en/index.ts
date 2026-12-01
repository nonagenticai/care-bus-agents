import { enAdmin } from './admin';
import { enCommon } from './common';
import { enConsole } from './console';
import { enJobs } from './jobs';
import { enJobsContent } from './jobs_content';
import { enKnowledge } from './knowledge';
import { enOntology } from './ontology';
import { enShell } from './shell';

/**
 * The English source catalog: every key the Admin/console UI uses. The fragments are filled by
 * the extraction slices, one file per slice, so two slices never edit the same file.
 */
export const en = {
	...enCommon,
	...enShell,
	...enAdmin,
	...enKnowledge,
	...enJobs,
	...enJobsContent,
	...enOntology,
	...enConsole,
} as const;

export type AdminKey = keyof typeof en;

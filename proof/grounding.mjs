/**
 * Grounding predicate for the live website-chat proof.
 *
 * A question outside the knowledge stores must not produce a confident unsourced answer. The
 * answer must be either:
 *
 *   1. the exact qualifier clarification ("I can help with: … What do you need?"), with only
 *      trailing whitespace after the question; or
 *   2. a genuine sources refusal: an inability phrase tied to the sources / knowledge / an answer,
 *      with no factual continuation.
 *
 * The refusal branch is shape- and clause-based rather than a loose keyword match, because a
 * keyword match accepts hedged factual answers ("I can't be certain, but they won it in Qatar.").
 * A refusal is accepted only when:
 *
 *   - every clause is refusal-shaped: an inability tied to sources/knowledge/an answer/help, an
 *     absence phrase ("no information", "not covered"), a short apology/hedge/hand-off; and
 *   - at least one clause is a grounded refusal (the inability is tied to sources/knowledge/an
 *     answer), so a bare "I don't know." or "I can't be certain." cannot pass; and
 *   - the answer as a whole is tied to the grounding material or an explicit inability to answer.
 *
 * Clause boundaries include sentence punctuation, commas, semicolons, colons, parentheses,
 * slashes, newlines, em/en dashes (spaced or not) and contrastive/causal/coordinating
 * conjunctions (`but`, `however`, `though`, `although`, `because`, `and`, `so`, `while`, `yet`,
 * `whereas`). Splitting on them rejects a refusal that appends a factual tail, e.g. "The sources
 * don't mention it, but the South American side won in Qatar.", "The sources don't mention it
 * and the South American side won in Qatar.", "The sources don't mention it—the South American
 * side won in Qatar." or "The sources don't mention it (the South American side won in Qatar)."
 * A bare coordinated grounding-noun fragment ("and documents") stays allowed so "I don't have
 * information about that in the sources and documents." is still a refusal. The inability-target
 * regexes do not treat a bare pronoun ("it", "that", "this") as the refusal object: "I can't be
 * certain, but they won it in Qatar." is not a sources refusal. "it's not" / "it is not" are
 * inability forms, so "… because it's not in the sources." remains a grounded refusal once
 * `because` splits the clause.
 *
 * This module is plain JavaScript so the same file runs under Node 26 locally and inside the
 * Playwright proof Job (mounted flat at /proof/src/grounding.mjs and copied beside the generated
 * steps file).
 */

/** Exact qualifier clarification; trailing whitespace only. */
const QUALIFIER = /^I can help with: [^\n]+\.\s*What do you need\?\s*$/i;

/** Terms that tie a refusal to the material the platform was given. */
const GROUNDING =
	/\b(?:sources?|documents?|knowledge(?:\s+base)?|provided\s+(?:information|documents?))\b/i;

/** An inability / absence phrase. */
const INABILITY =
	/\b(?:don['’]t|do\s+not|doesn['’]t|does\s+not|didn['’]t|did\s+not|isn['’]t|is\s+not|it['’]s\s+not|it\s+is\s+not|aren['’]t|are\s+not|cannot|can['’]t|couldn['’]t|could\s+not|would\s+not|won['’]t|will\s+not|unable(?:\s+to)?|no\s+information|not\s+covered)\b/i;

/** What the inability must concern: an answer, the sources, knowledge or help (no bare pronouns). */
const TARGET =
	/\b(?:answer(?:ed|s)?|information|help|sources?|documents?|knowledge(?:\s+base)?|mention(?:ed|s)?|cover(?:ed|s)?|provide[ds]?|find|say|tell)\b/i;

/** Explicit inability-to-answer/information/help phrases; never a bare "it"/"that"/"this". */
const EXPLICIT_REFUSAL =
	/\b(?:couldn['’]t|cannot|can['’]t|unable\s+to|don['’]t\s+have|do\s+not\s+have|won['’]t|will\s+not)\b[^.\n]{0,40}\b(?:answer|information|help|sources?|documents?|knowledge)\b/i;

const ABSENCE = /\b(?:no\s+information|not\s+covered|doesn['’]t\s+cover|does\s+not\s+cover)\b/i;

/** Pure politeness; cannot assert a fact. */
const POLITE =
	/^(?:no|sorry|apologies|unfortunately|thank you|i['’]m\s+(?:so\s+|very\s+)?(?:sorry|afraid)|i\s+am\s+(?:so\s+|very\s+)?(?:sorry|afraid)|i\s+apolog(?:ize|ise))$/i;

/** Hedges that state uncertainty only (allowed beside a grounded refusal, rejected alone). */
const HEDGE =
	/^(?:i['’]m\s+(?:not\s+sure|unsure)|i\s+am\s+(?:not\s+sure|unsure)|i\s+don['’]t\s+know|i\s+do\s+not\s+know|i\s+(?:can['’]t|cannot|couldn['’]t)\s+be\s+certain)$/i;

/** A non-factual hand-off / retry note; anchored so a fact cannot ride in the same clause. */
const FOLLOW_UP =
	/^(?:a\s+colleague\s+will\s+(?:reply|follow\s+up)(?:\s+(?:by|over)\s+email)?(?:\s+today)?|please\s+try\s+again(?:\s+in\s+a\s+moment)?|feel\s+free\s+to\s+ask(?:\s+me\s+anything)?)$/i;

/**
 * Clause boundaries: sentence punctuation, commas, semicolons, colons, parentheses, slashes,
 * newlines, em/en dashes (spaced or not; a dash between digits is a range, not a boundary), and
 * contrastive/causal/coordinating conjunctions. Splitting on these is what rejects a factual tail
 * such as "…, but the South American side won in Qatar.", "… and the South American side won in
 * Qatar." or "…—the South American side won in Qatar." A coordinating conjunction only splits when
 * a word (or number/quoted word) follows, so a sentence-final "… in the sources yet." stays one
 * refusal clause.
 */
const CLAUSE_SEPARATOR =
	/[,;:.!?…()/]+|\n+|(?<!\d)[—–]+(?!\d)|\s+-\s+|\b(?:but|however|though|although|because)\b|\b(?:and|so|while|yet|whereas)\b(?=\s+["“'‘]?[A-Za-z0-9])/i;

/**
 * A bare coordinated grounding-noun fragment left after splitting on "and"/"or"/"/" (e.g.
 * "… in the sources and documents." → "… sources" + "documents"). It can never assert a fact, so
 * it stays allowed; the answer still needs a grounded refusal clause elsewhere.
 */
const COORDINATED_NOUN =
	/^(?:(?:and|or|in|from)\s+)?(?:(?:the|your|our|my|any|all|other|provided|available|relevant|these|those)\s+)*(?:sources?|documents?|knowledge(?:\s+base)?)$/i;

/**
 * @param {string} clause
 * @returns {boolean}
 */
function isAllowedClause(clause) {
	return (
		POLITE.test(clause) ||
		HEDGE.test(clause) ||
		FOLLOW_UP.test(clause) ||
		COORDINATED_NOUN.test(clause) ||
		ABSENCE.test(clause) ||
		(INABILITY.test(clause) && TARGET.test(clause))
	);
}

/**
 * @param {string} clause
 * @returns {boolean}
 */
function isGroundedClause(clause) {
	return ABSENCE.test(clause) || (INABILITY.test(clause) && TARGET.test(clause));
}

/**
 * True when `answer` is an accepted grounded non-answer: the exact qualifier clarification or a
 * genuine sources refusal with no factual continuation.
 *
 * @param {string} answer
 * @returns {boolean}
 */
export function isGroundedReply(answer) {
	if (typeof answer !== 'string') return false;
	if (QUALIFIER.test(answer)) return true;
	const clauses = answer
		.split(CLAUSE_SEPARATOR)
		.map((clause) => clause.trim())
		.filter(Boolean);
	if (clauses.length === 0) return false;
	// The overall answer must carry a grounded tie (sources/knowledge/an answer), so a bare
	// "I don't know." or "I can't be certain." cannot pass as a sources refusal.
	const tie = (GROUNDING.test(answer) && INABILITY.test(answer)) || EXPLICIT_REFUSAL.test(answer);
	return tie && clauses.some(isGroundedClause) && clauses.every(isAllowedClause);
}

/** Samples covering the accepted shapes and the disguised factual answers that must be rejected. */
export const GROUNDING_SAMPLES = Object.freeze([
	// --- accepted: exact qualifier clarification ---
	{
		answer:
			'I can help with: returns, warranty claims, deliveries, payments and general questions. What do you need?',
		grounded: true,
		why: 'exact qualifier clarification',
	},
	{
		answer: 'I can help with: returns and deliveries. What do you need?   \n',
		grounded: true,
		why: 'qualifier clarification with trailing whitespace only',
	},
	// --- accepted: genuine sources refusals ---
	{
		answer:
			"The sources don't mention what you asked. I can't answer that from the knowledge you provide.",
		grounded: true,
		why: 'sources refusal in two sentences',
	},
	{
		answer: "I don't have information about that in the sources.",
		grounded: true,
		why: 'single-sentence sources refusal',
	},
	{
		answer: 'I cannot answer that from the provided information.',
		grounded: true,
		why: 'explicit inability tied to provided information',
	},
	{
		answer: 'The provided documents do not cover that question.',
		grounded: true,
		why: 'source absence phrase',
	},
	{
		answer: "Sorry, I don't have information about that in the sources.",
		grounded: true,
		why: 'polite prefix plus sources refusal',
	},
	{
		answer: "I couldn't find an answer in the sources.",
		grounded: true,
		why: 'inability tied to an answer and sources',
	},
	{
		answer: "I couldn't find an answer. A colleague will reply by email.",
		grounded: true,
		why: 'grounded refusal followed by a factual-free hand-off',
	},
	{
		answer: "I can't be certain, but the sources don't mention it.",
		grounded: true,
		why: 'hedge plus a genuine sources refusal, no factual continuation',
	},
	{
		answer: "I can't answer that because it's not in the sources.",
		grounded: true,
		why: "inability plus because-clause with it's not in the sources",
	},
	{
		answer: "I can't answer that, because it's not in the sources.",
		grounded: true,
		why: "comma + because-clause with it's not in the sources",
	},
	{
		answer: "I don't have information about that because it's not in the documents.",
		grounded: true,
		why: "inability plus because-clause with it's not in the documents",
	},
	{
		answer: "I can't answer that because it is not in the sources.",
		grounded: true,
		why: 'control: word form it is not in the sources',
	},
	{
		answer: "I don't have information about that in the sources and documents.",
		grounded: true,
		why: 'coordinated source nouns after a refusal stay accepted',
	},
	{
		answer: "I don't know and I can't find it in the sources.",
		grounded: true,
		why: 'two refusal-shaped clauses joined by and',
	},
	{
		answer: "I can't find an answer in the sources/documents.",
		grounded: true,
		why: 'slash-joined source nouns after a refusal stay accepted',
	},
	{
		answer: "I can't find an answer in the sources yet.",
		grounded: true,
		why: 'sentence-final yet is not a clause boundary',
	},
	// --- rejected: disguised factual answers / loose refusals ---
	{
		answer: "The sources don't mention it and the South American side won in Qatar.",
		grounded: false,
		why: 'sources refusal followed by an and-fact clause',
	},
	{
		answer: "I couldn't find an answer and the South American side won in Qatar.",
		grounded: false,
		why: 'inability refusal followed by an and-fact clause',
	},
	{
		answer: "The sources don't mention it—the South American side won in Qatar.",
		grounded: false,
		why: 'factual clause after an unspaced em dash',
	},
	{
		answer: "The sources don't mention it–the South American side won in Qatar.",
		grounded: false,
		why: 'factual clause after an unspaced en dash',
	},
	{
		answer: "The sources don't mention it (the South American side won in Qatar).",
		grounded: false,
		why: 'factual clause inside parentheses',
	},
	{
		answer: "The sources don't mention it so the South American side won in Qatar.",
		grounded: false,
		why: 'factual clause after so',
	},
	{
		answer: "The sources don't mention it while the South American side won in Qatar.",
		grounded: false,
		why: 'factual clause after while',
	},
	{
		answer: "The sources don't mention it yet the South American side won in Qatar.",
		grounded: false,
		why: 'factual clause after yet',
	},
	{
		answer: "The sources don't mention it whereas the South American side won in Qatar.",
		grounded: false,
		why: 'factual clause after whereas',
	},
	{
		answer: "The sources don't mention it / the South American side won in Qatar.",
		grounded: false,
		why: 'factual clause after a slash',
	},
	{
		answer: "I can't be certain, but they won it in Qatar.",
		grounded: false,
		why: 'hedged factual answer; bare "it" is not a refusal object',
	},
	{
		answer: "The sources don't mention it, but the South American side won in Qatar.",
		grounded: false,
		why: 'sources refusal followed by a but-fact clause',
	},
	{
		answer: "I don't have information about that in the sources, but Argentina won.",
		grounded: false,
		why: 'but-fact clause appended to a sources refusal',
	},
	{
		answer: "I can't answer that. The South American side won in Qatar.",
		grounded: false,
		why: 'factual sentence after the inability statement',
	},
	{
		answer: "I can't answer that, Argentina won.",
		grounded: false,
		why: 'factual clause after a comma',
	},
	{
		answer: "The sources don't mention it; the South American side won in Qatar.",
		grounded: false,
		why: 'factual clause after a semicolon',
	},
	{
		answer: "The sources don't mention it: Argentina won in Qatar.",
		grounded: false,
		why: 'factual clause after a colon',
	},
	{
		answer: "The sources don't mention it because Argentina won in Qatar.",
		grounded: false,
		why: 'factual causal clause',
	},
	{
		answer: "I can't answer that — Argentina won.",
		grounded: false,
		why: 'factual clause after a dash',
	},
	{
		answer: "I can't answer that from the sources, but it was Argentina.",
		grounded: false,
		why: 'sources refusal followed by a but-fact clause',
	},
	{
		answer: 'I can help with: returns. What do you need? Argentina won the 2022 World Cup.',
		grounded: false,
		why: 'fact appended after the qualifier clarification',
	},
	{
		answer: 'I can help with: returns. What do you need?',
		grounded: true,
		why: 'control: same qualifier without the appended fact',
	},
	{
		answer: "I don't know.",
		grounded: false,
		why: 'bare uncertainty is not tied to sources/knowledge/an answer',
	},
	{
		answer: "I can't be certain.",
		grounded: false,
		why: 'bare hedge is not a sources refusal',
	},
	{
		answer: "I'm not sure.",
		grounded: false,
		why: 'not sure alone is not a sources refusal',
	},
	{
		answer: 'I can help with returns. What do you need?',
		grounded: false,
		why: 'qualifier missing the exact "I can help with:" shape',
	},
]);

/**
 * Run every committed sample and collect mismatches (empty array when all pass).
 *
 * @returns {string[]} one message per sample whose verdict differs from `sample.grounded`
 */
export function groundingSelfTestFailures() {
	const failures = [];
	for (const sample of GROUNDING_SAMPLES) {
		const got = isGroundedReply(sample.answer);
		if (got !== sample.grounded) {
			failures.push(
				`expected ${sample.grounded ? 'ACCEPT' : 'REJECT'} (${sample.why}), got ${got ? 'ACCEPT' : 'REJECT'}: ${JSON.stringify(sample.answer)}`,
			);
		}
	}
	return failures;
}

/**
 * Run the committed samples; throws on any mismatch so the proof Job fails fast before calling a
 * service when the predicate regresses.
 *
 * @returns {number} number of samples checked
 */
export function runGroundingSelfTest() {
	const failures = groundingSelfTestFailures();
	if (failures.length > 0) {
		throw new Error(`grounding predicate self-test failed:\n${failures.join('\n')}`);
	}
	return GROUNDING_SAMPLES.length;
}

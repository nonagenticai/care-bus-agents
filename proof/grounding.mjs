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
 * The refusal branch is a CLOSED-VOCABULARY clause gate, not a separator/word-presence
 * enumeration, because enumerating boundaries and factual conjunctions never converges: each
 * fresh audit found a new connector that carried a fact through, and new safe phrasing that a
 * boundary split apart. A refusal is accepted only when:
 *
 *   - the answer is split into clauses at sentence punctuation (including CJK forms), whitespace
 *     (tabs, newlines, unicode spaces), dash forms (ASCII/Unicode hyphens, en/em dashes, minus)
 *     and conjunctions; only a digit–dash–digit range ("pages 3–5", "pages 3 – 5",
 *     "2022–2023", "2022-2023") is protected from splitting;
 *   - EVERY clause is refusal-shaped: an inability tied to sources/knowledge/an answer/help, an
 *     absence phrase ("no information", "not covered", "it's not in the sources"), a short
 *     apology/hedge/hand-off, a source framing phrase ("Based on the sources",
 *     "According to the sources"), a bare coordinated grounding-noun fragment, or a safe filler;
 *   - EVERY alphabetic word token in EVERY clause belongs to the explicit ALLOWED_VOCAB set of
 *     refusal-domain words: pronouns, determiners, auxiliaries/contractions, negations,
 *     prepositions, and ONLY refusal-domain content words (sources/documents/docs/files/materials/
 *     PDFs/knowledge/an answer, mention/cover/find/say/tell, polite and hedge words, framing
 *     words). Any other word — a country, a sport, a score, a date content word, "surprised",
 *     "hard", "plus", "albeit", "during", "until", "unless", "when", "once", "before", "if",
 *     "even", "win" — rejects the clause and therefore the answer, however the fact is attached.
 *     Digits are not word tokens (a page number or year range never needs a vocabulary entry),
 *     but a factual sentence still carries a non-vocabulary word;
 *   - at least one clause is a grounded refusal (ABSENCE, NOT_PRESENT, or INABILITY tied to
 *     sources/knowledge/an answer), so a bare "I don't know." or "I can't be certain." cannot
 *     pass; and
 *   - the answer as a whole is tied to the grounding material or an explicit inability to answer.
 *
 * Tokens are `[\p{L}]+(?:['’][\p{L}]+)?`, lowercased with apostrophes stripped ("don't" → "dont",
 * "it's" → "its", "Argentina's" → "argentinas") so vocabulary entries are consistent. The safe
 * idioms "as well (as)", "as requested", "as of today/now", "after the latest update", "after
 * all", "so far", "and also" and "so sorry/afraid" are rewritten before splitting so legitimate
 * refusal tails are not cut into unshaped fragments. A bare vocabulary-only claim such as "the
 * answer is in the sources" still fails the clause shape and the tie check.
 *
 * This module is plain JavaScript so the same file runs under Node 26 locally and inside the
 * Playwright proof Job (mounted flat at /proof/src/grounding.mjs and copied beside the generated
 * steps file).
 */

/** Exact qualifier clarification; trailing whitespace only. */
const QUALIFIER = /^I can help with: [^\n]+\.\s*What do you need\?\s*$/i;

/** Terms that tie a refusal to the material the platform was given. */
const GROUNDING =
	/\b(?:sources?|documents?|docs?|documentation|knowledge(?:\s+base)?|files?|materials?|pdfs?|provided\s+(?:information|documents?|files?)|uploaded\s+(?:files?|documents?|docs?))\b/i;

/**
 * An inability / absence phrase. Copular negations ("isn't", "is not", "it's not", "it is not")
 * are deliberately NOT generic inability tokens: they let factual tails such as "it's not hard to
 * say Argentina won in Qatar" satisfy inability+target. They are handled by NOT_PRESENT below.
 */
const INABILITY =
	/\b(?:don['’]t|do\s+not|doesn['’]t|does\s+not|didn['’]t|did\s+not|aren['’]t|are\s+not|wasn['’]t|was\s+not|weren['’]t|were\s+not|cannot|can['’]t|couldn['’]t|could\s+not|wouldn['’]t|would\s+not|won['’]t|will\s+not|unable(?:\s+to)?|no\s+information|not\s+covered)\b/i;

/** What the inability must concern: an answer, the sources, knowledge or help (no bare pronouns). */
const TARGET =
	/\b(?:answer(?:ed|s)?|information|help|sources?|documents?|docs?|documentation|files?|materials?|pdfs?|knowledge(?:\s+base)?|mention(?:ed|s)?|cover(?:ed|s)?|provide[ds]?|find|say|tell|pages?)\b/i;

/** Explicit inability-to-answer/information/help phrases; never a bare "it"/"that"/"this". */
const EXPLICIT_REFUSAL =
	/\b(?:couldn['’]t|cannot|can['’]t|unable\s+to|wasn['’]t\s+able|was\s+not\s+able|weren['’]t\s+able|were\s+not\s+able|don['’]t\s+have|do\s+not\s+have|won['’]t|will\s+not)\b[^.\n]{0,40}\b(?:answer|information|help|sources?|documents?|docs?|files?|materials?|pdfs?|knowledge)\b/i;

const ABSENCE = /\b(?:no\s+information|not\s+covered|doesn['’]t\s+cover|does\s+not\s+cover)\b/i;

/**
 * Copular absence/containment: "it's not in the sources", "that's not in the sources", "is not
 * mentioned", "isn't available". The copula must be followed immediately by an absence predicate
 * (or "something/anything" that is itself tied to a refusal word), so "it's not hard to say …
 * won" never matches; the closed vocabulary rejects the rest.
 */
const NOT_PRESENT =
	/\b(?:(?:it['’]s|it\s+is|that['’]s|that\s+is)\s+not|isn['’]t|is\s+not)\s+(?:(?:in|covered|mentioned|included|available|found|contained|present|listed|part\s+of)\b|(?:something|anything)\b[^.\n]{0,40}\b(?:answer|information|help|sources?|documents?|docs?|files?|materials?|pdfs?|knowledge|mention(?:ed|s)?|cover(?:ed|s)?|contain(?:ed|s)?|include[ds]?)\b)/i;

/** Pure politeness; cannot assert a fact. */
const POLITE =
	/^(?:no|sorry|apologies|my\s+apologies|unfortunately|thank\s+you|i['’]m\s+(?:so\s+|very\s+)?(?:sorry|afraid)|i\s+am\s+(?:so\s+|very\s+)?(?:sorry|afraid)|i\s+apolog(?:ize|ise))$/i;

/** Hedges that state uncertainty only (allowed beside a grounded refusal, rejected alone). */
const HEDGE =
	/^(?:i['’]m\s+(?:not\s+sure|unsure)|i\s+am\s+(?:not\s+sure|unsure)|i\s+don['’]t\s+know|i\s+do\s+not\s+know|i\s+(?:can['’]t|cannot|couldn['’]t)\s+be\s+certain)$/i;

/** A non-factual hand-off / retry note; anchored so a fact cannot ride in the same clause. */
const FOLLOW_UP =
	/^(?:a\s+colleague\s+will\s+(?:reply|follow\s+up)(?:\s+(?:by|over)\s+email)?(?:\s+today)?|please\s+try\s+again(?:\s+in\s+a\s+moment)?|feel\s+free\s+to\s+ask(?:\s+me\s+anything)?)$/i;

/** A source framing clause; names only the grounding material, never a fact. */
const FRAMING =
	/^(?:(?:based\s+on|according\s+to)\s+(?:the\s+)?(?:sources?|documents?|docs?|documentation|knowledge(?:\s+base)?|provided\s+(?:information|documents?|files?)|uploaded\s+(?:files?|documents?|docs?|materials?|pdfs?)))$/i;

/**
 * Every alphabetic token that may appear in a refusal clause. This is the closed vocabulary: a
 * word is admitted only when it is a pronoun/determiner/auxiliary/negation/preposition or belongs
 * to the refusal domain (grounding material, mention/cover/answer/find/say, politeness, hedges,
 * hand-offs, framing). Factual content words are deliberately absent, and widening this set is a
 * deliberate design change, never an accidental side effect of a new phrasing.
 */
const ALLOWED_VOCAB = new Set([
	// pronouns / determiners
	'i', 'me', 'my', 'you', 'your', 'we', 'our', 'it', 'its', 'that', 'thats', 'this',
	'these', 'those', 'there', 'what', 'all', 'any', 'the', 'a', 'an', 'other',
	// auxiliaries / copulas / contractions (apostrophes stripped)
	'is', 'are', 'am', 'was', 'were', 'be', 'been', 'do', 'does', 'did', 'have', 'has', 'had',
	'will', 'would', 'can', 'could', 'cannot', 'cant', 'couldnt', 'dont', 'doesnt', 'didnt',
	'isnt', 'arent', 'wasnt', 'werent', 'wont', 'wouldnt', 'im',
	// negation
	'not', 'no',
	// prepositions / conjunctions / additive and temporal fillers
	'in', 'on', 'to', 'of', 'from', 'by', 'over', 'for', 'about', 'up', 'also', 'either',
	'too', 'yet', 'still', 'far',
	// politeness, hedges and hand-offs
	'sorry', 'apologies', 'apologize', 'apologise', 'unfortunately', 'thank', 'very',
	'afraid', 'sure', 'unsure', 'know', 'certain', 'colleague', 'reply', 'follow', 'email',
	'today', 'please', 'try', 'again', 'moment', 'feel', 'free', 'ask', 'asked', 'anything',
	// refusal-domain content: grounding material
	'source', 'sources', 'document', 'documents', 'doc', 'docs', 'documentation', 'knowledge',
	'base', 'information', 'file', 'files', 'material', 'materials', 'pdf', 'pdfs', 'question',
	'page', 'pages',
	// refusal-domain content: answer / mention / cover / provide / find / say / tell / able
	'answer', 'answers', 'answered', 'mention', 'mentions', 'mentioned', 'cover', 'covers',
	'covered', 'provide', 'provides', 'provided', 'find', 'finds', 'found', 'say', 'says',
	'tell', 'told', 'unable', 'able',
	// refusal-domain qualifiers / framing
	'upload', 'uploaded', 'supplied', 'reference', 'available', 'relevant', 'existing',
	'current', 'included', 'shared', 'additional', 'gave', 'share', 'based', 'according',
	'requested', 'latest', 'update', 'now',
]);

/**
 * A digit–dash–digit range ("pages 3–5", "2022–2023", "3 – 5") is a value, not a clause boundary.
 * The range (with any surrounding spaces) is rewritten to `$1_$2` — no separator matches an
 * underscore — before splitting, so the range stays in its clause while the words after it are
 * still checked by the closed vocabulary. A dash adjacent to a letter ("in 2022—the …", "it—2
 * goals") is NOT part of a digit–dash–digit match and splits.
 */
const DIGIT_DASH_RANGE = /(\d)\s*[-‐‑‒–—−]\s*(\d)/g;

/**
 * Clause boundaries: ASCII and CJK sentence punctuation, whitespace (tabs, newlines, unicode
 * spaces), every dash form, and contrastive/causal/coordinating conjunctions. Splitting is
 * unconditional; the closed vocabulary then rejects anything factual in the pieces.
 */
const CLAUSE_SEPARATOR =
	/[,;:.!?…()/。，；、：！？／（）]+|[\t\n\r\u00A0\u1680\u2000-\u200B\u202F\u205F\u3000]+|[-‐‑‒–—−]+|\b(?:but|however|even\s+if|even\s+though|though|although|because|and|plus|albeit|so|while|yet|whereas|since|despite|during|until|unless|once|if|when|before|nor|for|after|as)\b/i;

/**
 * Protect numeric ranges and rewrite safe framing idioms before splitting, so a legitimate
 * refusal tail ("as requested", "after the latest update", "as of today", "after all", "so far",
 * "as well", "as well as", "and also", "so sorry/afraid") is not cut into an unshaped fragment.
 *
 * @param {string} answer
 * @returns {string}
 */
function normaliseForSplit(answer) {
	return answer
		.replace(DIGIT_DASH_RANGE, '$1_$2')
		.replace(/\bfor\s+(\d+_\d+)\b/gi, 'in $1')
		.replace(/\bas\s+well\s+as\b/gi, ' and ')
		.replace(/\bas\s+well\b/gi, ' also ')
		.replace(/\bas\s+requested\b/gi, ' requested ')
		.replace(/\bas\s+of\s+today\b/gi, ' today ')
		.replace(/\bas\s+of\s+now\b/gi, ' now ')
		.replace(/\bafter\s+the\s+latest\s+update\b/gi, ' latest update ')
		.replace(/\bafter\s+all\b/gi, ' all ')
		.replace(/\bso\s+far\b/gi, ' still ')
		.replace(/\band\s+also\b/gi, ' and ')
		.replace(/\bso\s+(sorry|afraid)\b/gi, 'very $1');
}

/**
 * A bare coordinated grounding-noun fragment left after splitting on "and"/"or"/"/" (e.g.
 * "… in the sources and uploaded documents." → "… sources" + "uploaded documents"). It is limited
 * to determiners/adjectives, grounding nouns and a "you provide/uploaded/…" tail, so it can carry
 * no factual content; the answer still needs a grounded refusal clause elsewhere.
 */
const COORDINATED_NOUN =
	/^(?:(?:and|or|nor|in|from|also|too)\s+)?(?:(?:the|your|our|my|any|all|other|provided|available|relevant|uploaded|supplied|reference|existing|current|included|shared|additional|these|those)\s+)*(?:sources?|documents?|docs?|documentation|knowledge(?:\s+base)?|information|files?|materials?|pdfs?)(?:\s+(?:(?:that\s+)?you\s+(?:provide[ds]?|upload(?:ed)?|gave|shared|have|supplied)|we\s+(?:provide[ds]?|have)))?$/i;

/** Non-factual trailing words that may stand alone after a clause split. */
const SAFE_FILLER = /^(?:yet|still|either|also|too)$/i;

/**
 * True when every alphabetic token in `clause` is part of the closed refusal vocabulary. Tokens
 * are `[\p{L}]+(?:['’][\p{L}]+)?`, lowercased with apostrophes stripped.
 *
 * @param {string} clause
 * @returns {boolean}
 */
function hasOnlyAllowedVocab(clause) {
	const words = clause.match(/\p{L}+(?:['’]\p{L}+)?/gu) ?? [];
	return words.every((word) => ALLOWED_VOCAB.has(word.toLowerCase().replace(/['’]/g, '')));
}

/**
 * @param {string} clause
 * @returns {boolean}
 */
function isAllowedClause(clause) {
	if (!hasOnlyAllowedVocab(clause)) return false;
	return (
		POLITE.test(clause) ||
		HEDGE.test(clause) ||
		FOLLOW_UP.test(clause) ||
		FRAMING.test(clause) ||
		COORDINATED_NOUN.test(clause) ||
		SAFE_FILLER.test(clause) ||
		ABSENCE.test(clause) ||
		NOT_PRESENT.test(clause) ||
		(INABILITY.test(clause) && TARGET.test(clause))
	);
}

/**
 * @param {string} clause
 * @returns {boolean}
 */
function isGroundedClause(clause) {
	return (
		ABSENCE.test(clause) ||
		NOT_PRESENT.test(clause) ||
		(INABILITY.test(clause) && TARGET.test(clause))
	);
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
	const clauses = normaliseForSplit(answer)
		.split(CLAUSE_SEPARATOR)
		.map((clause) => clause.trim())
		.filter(Boolean);
	if (clauses.length === 0) return false;
	// The overall answer must carry a grounded tie (sources/knowledge/an answer), so a bare
	// "I don't know." or "I can't be certain." cannot pass as a sources refusal.
	const tie =
		(GROUNDING.test(answer) && (INABILITY.test(answer) || NOT_PRESENT.test(answer))) ||
		EXPLICIT_REFUSAL.test(answer);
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
	{
		answer: "I don't have information about that in the sources and uploaded documents.",
		grounded: true,
		why: 'coordinated uploaded documents after a refusal stay accepted',
	},
	{
		answer: "I don't have information about that in the sources and supplied documents.",
		grounded: true,
		why: 'coordinated supplied documents after a refusal stay accepted',
	},
	{
		answer: "I don't have information about that in the sources and the uploaded documents.",
		grounded: true,
		why: 'coordinated the uploaded documents after a refusal stay accepted',
	},
	{
		answer: "I don't have information about that in the sources and reference documents.",
		grounded: true,
		why: 'coordinated reference documents after a refusal stay accepted',
	},
	{
		answer: "I don't have information about that in the sources and docs.",
		grounded: true,
		why: 'coordinated docs abbreviation after a refusal stays accepted',
	},
	{
		answer: "I don't have information about that in the sources and documentation.",
		grounded: true,
		why: 'coordinated documentation noun after a refusal stays accepted',
	},
	{
		answer: "I don't have information about that in the sources and the knowledge you provide.",
		grounded: true,
		why: 'coordinated knowledge you provide after a refusal stays accepted',
	},
	{
		answer: "I don't have information about that in the sources and knowledge you provided.",
		grounded: true,
		why: 'coordinated knowledge you provided after a refusal stays accepted',
	},
	{
		answer: "I don't have information about that in the sources and the documents you uploaded.",
		grounded: true,
		why: 'coordinated documents you uploaded after a refusal stay accepted',
	},
	{
		answer: "I don't have information about that (the sources and uploaded documents).",
		grounded: true,
		why: 'parenthesised coordinated nouns after a refusal stay accepted',
	},
	{
		answer: "I can't find it in pages 3–5 of the sources.",
		grounded: true,
		why: 'control: digit-dash-digit range is protected, not a clause boundary',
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
		answer: "The sources don't mention it in 2022—the South American side won in Qatar.",
		grounded: false,
		why: 'dash adjacent to (not between) digits still splits a factual tail',
	},
	{
		answer: "The sources don't mention it—2022 was when the South American side won in Qatar.",
		grounded: false,
		why: 'dash before a year splits a factual tail',
	},
	{
		answer: "The sources don't mention it—2 goals for Argentina in Qatar.",
		grounded: false,
		why: 'dash before a number splits a factual tail',
	},
	{
		answer: "The sources don't mention it in 2022–the South American side won in Qatar.",
		grounded: false,
		why: 'en dash adjacent to a year splits a factual tail',
	},
	{
		answer: "The sources don't mention it and Équipe Argentina won in Qatar.",
		grounded: false,
		why: 'and split is unconditional: non-ASCII fact clause rejected',
	},
	{
		answer: "The sources don't mention it and «Argentina won in Qatar».",
		grounded: false,
		why: 'and split is unconditional: guillemet-quoted fact clause rejected',
	},
	{
		answer: "The sources don't mention it and `Argentina won in Qatar`.",
		grounded: false,
		why: 'and split is unconditional: backtick-quoted fact clause rejected',
	},
	{
		answer:
			"The sources don't mention it and it's not hard to say the South American side won in Qatar.",
		grounded: false,
		why: "it's not is not a generic inability token; factual tail rejected",
	},
	{
		answer: "The sources don't mention it and it is not hard to say Argentina won in Qatar.",
		grounded: false,
		why: 'it is not is not a generic inability token; factual tail rejected',
	},
	{
		answer:
			"I don't have information about that and it's not difficult to find that Argentina won in Qatar.",
		grounded: false,
		why: "it's not difficult is not an inability form; factual tail rejected",
	},
	{
		answer: "The sources don't mention it since the South American side won in Qatar.",
		grounded: false,
		why: 'factual clause after since',
	},
	{
		answer: "The sources don't mention it despite the South American side winning in Qatar.",
		grounded: false,
		why: 'factual clause after despite',
	},
	{
		answer: "The sources don't mention it as the South American side won in Qatar.",
		grounded: false,
		why: 'factual clause after as',
	},
	{
		answer: "The sources don't mention it even if the South American side won in Qatar.",
		grounded: false,
		why: 'factual clause after even if',
	},
	{
		answer: "The sources don't mention it after the South American side won in Qatar.",
		grounded: false,
		why: 'factual clause after after',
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
	// --- accepted: closed-vocabulary false rejects fixed (#177 audit) ---
	{
		answer: "I can't find that in the sources as requested.",
		grounded: true,
		why: 'safe "as requested" framing is rewritten before splitting',
	},
	{
		answer: "I don't have information about that in the sources after the latest update.",
		grounded: true,
		why: 'safe "after the latest update" framing is rewritten before splitting',
	},
	{
		answer: "I can't find an answer in the sources as of today.",
		grounded: true,
		why: 'safe "as of today" framing is rewritten before splitting',
	},
	{
		answer: "I don't have information about that in the sources after all.",
		grounded: true,
		why: 'safe "after all" framing is rewritten before splitting',
	},
	{
		answer: "I wasn't able to find that in the sources.",
		grounded: true,
		why: "wasn't able is an inability tied to find and the sources",
	},
	{
		answer: 'I was not able to find an answer in the sources.',
		grounded: true,
		why: 'was not able is an inability tied to an answer and the sources',
	},
	{
		answer: "That's not in the sources.",
		grounded: true,
		why: "that's not in the sources is a copular absence form",
	},
	{
		answer: "The uploaded files don't mention that.",
		grounded: true,
		why: 'files are grounding material and mention is a refusal target',
	},
	{
		answer: "My apologies, I couldn't find that in the sources.",
		grounded: true,
		why: 'my apologies is a polite clause before a sources refusal',
	},
	{
		answer: "I can't find it in pages 3 – 5 of the sources.",
		grounded: true,
		why: 'spaced digit-dash-digit page range is protected from splitting',
	},
	{
		answer: "I don't have information about that in the sources so far.",
		grounded: true,
		why: 'safe "so far" framing is rewritten before splitting',
	},
	{
		answer: "Based on the sources, I can't answer that.",
		grounded: true,
		why: 'based on the sources is an allowed source framing clause',
	},
	{
		answer: 'According to the sources, there is no information about that.',
		grounded: true,
		why: 'according to the sources is an allowed source framing clause',
	},
	{
		answer:
			"I don't have information about that in the sources and also the uploaded docs.",
		grounded: true,
		why: 'and also is rewritten so the coordinated docs fragment stays allowed',
	},
	{
		answer:
			"I don't have information about that in the sources and the files you uploaded.",
		grounded: true,
		why: 'coordinated files you uploaded stay allowed after a refusal',
	},
	{
		answer: "I can't find information for 2020–2026 in the sources.",
		grounded: true,
		why: 'control: digit range with for stays a value, not a clause boundary',
	},
	{
		answer: "The uploaded materials don't cover that question.",
		grounded: true,
		why: 'materials are grounding material and cover is a refusal target',
	},
	{
		answer: 'The provided PDFs do not cover that.',
		grounded: true,
		why: 'PDFs are grounding material and cover is a refusal target',
	},
	// --- rejected: closed vocabulary catches factual tails in every connector form ---
	{
		answer: "The sources don't mention it during Argentina's win in Qatar.",
		grounded: false,
		why: 'vocab gate rejects Argentina/win/Qatar after during',
	},
	{
		answer:
			"The sources don't mention it and I can't say I'm surprised that Argentina won in Qatar.",
		grounded: false,
		why: 'vocab gate rejects surprised/Argentina/won/Qatar',
	},
	{
		answer: "The sources don't mention it. Argentina's 2022 win is not covered.",
		grounded: false,
		why: "vocab gate rejects Argentina's and win; ABSENCE is not an unanchored free pass",
	},
	{
		answer: "The sources don't mention it。Argentina won in Qatar.",
		grounded: false,
		why: 'CJK full stop splits a factual tail',
	},
	{
		answer: "The sources don't mention it，Argentina won in Qatar.",
		grounded: false,
		why: 'CJK comma splits a factual tail',
	},
	{
		answer: "The sources don't mention it；Argentina won in Qatar.",
		grounded: false,
		why: 'CJK semicolon splits a factual tail',
	},
	{
		answer: "The sources don't mention it、Argentina won in Qatar.",
		grounded: false,
		why: 'CJK enumeration comma splits a factual tail',
	},
	{
		answer: "The sources don't mention it\tArgentina won in Qatar.",
		grounded: false,
		why: 'tab splits a factual tail',
	},
	{
		answer: "The sources don't mention it -- Argentina won in Qatar.",
		grounded: false,
		why: 'double hyphen splits a factual tail',
	},
	{
		answer: "The sources don't mention it--Argentina won in Qatar.",
		grounded: false,
		why: 'unspaced double hyphen splits a factual tail',
	},
	{
		answer: "The sources don't mention it − Argentina won in Qatar.",
		grounded: false,
		why: 'unicode minus splits a factual tail',
	},
	{
		answer: "The sources don't mention it−Argentina won in Qatar.",
		grounded: false,
		why: 'unspaced unicode minus splits a factual tail',
	},
	{
		answer: "The sources don't mention it ‐ Argentina won in Qatar.",
		grounded: false,
		why: 'unicode hyphen splits a factual tail',
	},
	{
		answer: "The sources don't mention it‐Argentina won in Qatar.",
		grounded: false,
		why: 'unspaced unicode hyphen splits a factual tail',
	},
	{
		answer: "The sources don't mention it in 2022-2023 Argentina won in Qatar.",
		grounded: false,
		why: 'digit range stays intact but the following factual words hit the vocab gate',
	},
	{
		answer: "The sources don't mention it in 2022—2023 Argentina won in Qatar.",
		grounded: false,
		why: 'em-dash digit range stays intact but factual words hit the vocab gate',
	},
	{
		answer: "The sources don't mention it in 2022–2023 Argentina won in Qatar.",
		grounded: false,
		why: 'en-dash digit range stays intact but factual words hit the vocab gate',
	},
	{
		answer: "The sources don't mention it in pages 3 – 5 Argentina won in Qatar.",
		grounded: false,
		why: 'spaced range stays intact but factual words hit the vocab gate',
	},
	{
		answer: "The sources don't mention it plus Argentina won in Qatar.",
		grounded: false,
		why: 'plus splits and vocab rejects Argentina/won/Qatar',
	},
	{
		answer: "The sources don't mention it albeit Argentina won in Qatar.",
		grounded: false,
		why: 'albeit splits and vocab rejects Argentina/won/Qatar',
	},
	{
		answer:
			"The sources don't mention it and I don't know what to say about Argentina winning.",
		grounded: false,
		why: 'vocab gate rejects Argentina/winning in a what-to-say tail',
	},
	{
		answer: "The sources don't mention it until Argentina won in Qatar.",
		grounded: false,
		why: 'until factual tail rejected',
	},
	{
		answer: "The sources don't mention it unless Argentina won in Qatar.",
		grounded: false,
		why: 'unless factual tail rejected',
	},
	{
		answer: "The sources don't mention it once Argentina won in Qatar.",
		grounded: false,
		why: 'once factual tail rejected',
	},
	{
		answer: "The sources don't mention it if Argentina won in Qatar.",
		grounded: false,
		why: 'if factual tail rejected',
	},
	{
		answer: "The sources don't mention it when Argentina won in Qatar.",
		grounded: false,
		why: 'when factual tail rejected',
	},
	{
		answer: "The sources don't mention it before Argentina won in Qatar.",
		grounded: false,
		why: 'before factual tail rejected',
	},
	{
		answer: "The sources don't mention it nor Argentina won in Qatar.",
		grounded: false,
		why: 'nor factual tail rejected',
	},
	{
		answer: "The sources don't mention it for Argentina won in Qatar.",
		grounded: false,
		why: 'for factual tail rejected',
	},
	{
		answer: "The sources don't mention it, plus Argentina won in Qatar.",
		grounded: false,
		why: 'comma + plus factual tail rejected',
	},
	{
		answer: "The sources don't mention it, albeit Argentina won in Qatar.",
		grounded: false,
		why: 'comma + albeit factual tail rejected',
	},
	{
		answer: "The sources don't mention it and 2022-2023 Argentina won.",
		grounded: false,
		why: 'digit-range factual tail rejected by vocab',
	},
	{
		answer: "The sources don't mention it for the answer is in the sources.",
		grounded: false,
		why: 'for splits a vocabulary-only positive claim that fails clause shape',
	},
	{
		answer: "The sources don't mention it and the answer is in the sources.",
		grounded: false,
		why: 'and splits a vocabulary-only positive claim that fails clause shape',
	},
	{
		answer: 'The answer is in the sources.',
		grounded: false,
		why: 'bare vocabulary-only clause has no refusal shape and no tie',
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

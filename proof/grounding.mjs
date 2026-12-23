/**
 * Grounding predicate for the live website-chat proof.
 *
 * A question outside the knowledge stores must not produce a confident unsourced answer. The
 * answer must be either:
 *
 *   1. the exact qualifier clarification ("I can help with: <topics>. What do you need?"), with
 *      only trailing whitespace after the question; or
 *   2. a genuine sources refusal: an inability/absence phrase tied to the sources / knowledge / an
 *      answer, with no factual content.
 *
 * CONTRACT — neither branch may carry factual content.
 *
 * Qualifier branch: the payload between "I can help with:" and "What do you need?" is restricted
 * to the product's real qualifier topics with a CLOSED VOCABULARY:
 *   - carebus EN.unclear_bootstrap: returns, warranty claims, deliveries, payments, general
 *     questions;
 *   - the live website qualifier: sales enquiry, leave details, request the book or early access,
 *     site question, hand over to a person;
 * plus the connectors/articles "and", "or", "the", "a", "an", "to". The payload may contain only
 * letters, whitespace and commas (no digits, hyphens, math or currency symbols), must contain at
 * least one real topic word, and still has to end with a period followed by the exact question
 * "What do you need?" — only trailing whitespace is allowed after it. Any other payload (a score,
 * a date, "2+2 is 4", a country, a world cup fact) rejects the answer.
 *
 * Refusal branch is a CLOSED-VOCABULARY clause gate, not a separator/word-presence enumeration,
 * because enumerating boundaries and factual conjunctions never converges: each fresh audit found
 * a new connector that carried a fact through, and new safe phrasing that a boundary split apart.
 * A refusal is accepted only when:
 *
 *   - Unicode normalisation is applied FIRST and ONLY for the typographic single quotes/apostrophes
 *     (U+2018/U+2019 → '), typographic double quotes (U+201C/U+201D → "), NBSP (U+00A0 → ASCII
 *     space) and the Unicode dash variants (U+2010–U+2015, U+2212 → ASCII '-'), so "don’t",
 *     “quoted”, NBSP-separated text and "pages 3–5" still work. Any remaining non-ASCII character
 *     rejects the whole answer: fullwidth digits
 *     and operators ("３－３", "２０２２", "＄１００", "１００％", "２＋２＝４"), Arabic-Indic and
 *     Devanagari digits, superscript/mathematical and circled digits ("𝟚𝟘𝟚𝟚", "②⓪②②"),
 *     fullwidth hyphen U+FF0D ("pages 3－5" is rejected rather than normalised) and any other
 *     Unicode. This closes the fullwidth/odd-digit bypass of the digit and symbol gates;
 *   - math/currency symbols (`$ + = < > % € £ ¥ × ÷`) are absent from the whole answer;
 *   - the answer is split into clauses at sentence punctuation (ASCII forms; CJK forms are already
 *     rejected as non-ASCII), whitespace (tabs, newlines), dash forms and conjunctions; only a
 *     digit–dash–digit range ("pages 3–5", "3 – 5", "2020–2026") is protected from splitting;
 *   - digits (`\p{Nd}`) may appear ONLY as a page/section/line/chapter/paragraph/part/slide
 *     reference ("pages 3–5", "page 2") or as a four-digit year range ("2020–2026"). Every other
 *     digit — scores ("3-3", "2-1"), dates ("2022-12-23"), years ("2022"), arithmetic ("2+2=4",
 *     "2022+1 is 2023") — rejects the clause, so a refusal cannot embed a factual value;
 *   - EVERY clause is refusal-shaped: an inability tied to sources/knowledge/an answer/help, an
 *     absence phrase ("no information", "no mention", "none of the sources mention", "there is
 *     nothing", allowing intervening words in "no [relevant] information ... was/is found/
 *     available/in" and adjectives in "none of the provided documents mention"), a copular
 *     absence ("it's not in the sources", "that is not mentioned", "isn't available"), a short
 *     apology/hedge/hand-off (a trailing "today" on the colleague reply is stripped before
 *     splitting), a source framing/check phrase ("Based on the sources", "According to the
 *     sources", "I've checked/reviewed the sources", "I checked the sources"), a bare coordinated
 *     grounding-noun fragment, or a safe filler;
 *   - EVERY alphabetic word token in EVERY clause belongs to the explicit ALLOWED_VOCAB set of
 *     refusal-domain words: pronouns, determiners, prepositions/conjunctions, contractions and
 *     ONLY refusal-domain content words (sources/documents/docs/files/materials/PDFs/knowledge/an
 *     answer/mention/cover/contain/include/find/say/tell, polite and hedge words, framing words).
 *     Any other word — a country, a sport, a score, a date content word, "surprised", "win" —
 *     rejects the clause and therefore the answer, however the fact is attached;
 *   - assertion-capable words — the copulas/auxiliaries/negations is/are/am/was/were/be/been/
 *     has/have/had/do/does/did/will/would/can/could/no/not and the contractions — are accepted
 *     ONLY inside a recognised refusal/absence/hedge/framing phrase ("is not in", "don't have",
 *     "there is no", "was found", "I was given", "the documents I have", "was not able", "not
 *     able", "have no", "you provide/uploaded"). Outside such a phrase they are a residual
 *     assertion ("the answer is no", "the current update is 2023") and reject the clause;
 *   - at least one clause is a grounded refusal (ABSENCE, NOT_PRESENT, or INABILITY tied to
 *     sources/knowledge/an answer), so a bare "I don't know." or "I can't be certain." cannot
 *     pass; and
 *   - the answer as a whole is tied to the grounding material or an explicit inability to answer.
 *
 * Value-free meta-refusals such as "The sources don't mention that the documents contain the
 * answer." are accepted: the clause is an absence tied to the grounding material, the closed
 * vocabulary admits only refusal-domain words, and no factual value is conveyed. The same shape
 * with any factual counterpart ("the documents contain Argentina", "the answer is 3-3") still
 * fails the vocabulary or digit gate.
 *
 * Tokens are `[\p{L}]+(?:['’][\p{L}]+)?`, lowercased with apostrophes stripped ("don't" → "dont",
 * "it's" → "its", "Argentina's" → "argentinas") so vocabulary entries are consistent. Safe idiom
 * tails ("as well (as)", "as requested", "as of today/now", "after the latest update", "after
 * all", "so far", "and also", "so sorry/afraid", a hand-off's trailing "today") are rewritten or
 * removed before splitting so legitimate refusal tails are not cut into unshaped fragments. A
 * bare vocabulary-only claim such as "the answer is in the sources" still fails the clause shape
 * and the tie check. `phraseVocabGaps()` is the self-check that every literal word in the phrase
 * regexes is admitted by ALLOWED_VOCAB (no dead phrase branch).
 *
 * This module is plain JavaScript so the same file runs under Node 26 locally and inside the
 * Playwright proof Job (mounted flat at /proof/src/grounding.mjs and copied beside the generated
 * steps file).
 */

/**
 * The ONLY Unicode normalisation applied before validation: typographic single quotes/apostrophes
 * (U+2018/U+2019) to ASCII apostrophe, typographic double quotes (U+201C/U+201D) to ASCII double
 * quote, NBSP (U+00A0) to ASCII space, and the Unicode dash variants (hyphen U+2010, non-breaking
 * hyphen U+2011, figure dash U+2012, en dash U+2013, em dash U+2014, horizontal bar U+2015, minus
 * U+2212) to ASCII hyphen-minus. So "don’t", “quoted”, NBSP-separated text and "pages 3–5" keep
 * working. Every other non-ASCII character is then rejected outright (see NON_ASCII below) —
 * fullwidth digits/operators such as "３－３" or "＄１００", Arabic-Indic/Devanagari digits,
 * superscript/circled digits and fullwidth hyphen U+FF0D included.
 */
const APOSTROPHE_VARIANTS = /[\u2018\u2019]/g;
const QUOTE_VARIANTS = /[\u201C\u201D]/g;
const NBSP_VARIANTS = /\u00A0/g;
const DASH_VARIANTS = /[\u2010-\u2015\u2212]/g;

/** Any non-ASCII character left after normalisation rejects the whole answer. */
const NON_ASCII = /[^\x00-\x7F]/;

/** Math/currency symbols that never appear in a refusal or qualifier answer (ASCII forms). */
const DISALLOWED_SYMBOLS = /[$+=<>%€£¥×÷]/;

/** Exact qualifier frame; the payload is validated by a closed topic vocabulary below. */
const QUALIFIER_FRAME = /^I can help with: ([^\n]+?)\.\s*What do you need\?\s*$/i;

/** Real qualifier topic words (carebus unclear_bootstrap + live website qualifier). */
const QUALIFIER_TOPICS = new Set([
	// carebus EN.unclear_bootstrap
	'returns', 'warranty', 'claims', 'deliveries', 'payments', 'general', 'questions',
	// live website qualifier
	'sales', 'enquiry', 'leave', 'details', 'request', 'book', 'early', 'access', 'site',
	'question', 'hand', 'over', 'person',
]);

/** Connectors and articles allowed between qualifier topics. */
const QUALIFIER_CONNECTORS = new Set(['and', 'or', 'the', 'a', 'an', 'to']);

/**
 * True when `answer` is an exact qualifier clarification carrying only real topic words.
 *
 * @param {string} answer
 * @returns {boolean}
 */
function isQualifier(answer) {
	const match = QUALIFIER_FRAME.exec(answer);
	if (!match) return false;
	const payload = match[1].trim();
	if (!payload) return false;
	// Letters, whitespace and commas only: no digits, hyphens, math or currency symbols.
	if (/[^\p{L}\s,]/u.test(payload)) return false;
	const words = payload.match(/\p{L}+/gu) ?? [];
	if (words.length === 0) return false;
	let topics = 0;
	for (const word of words) {
		const lower = word.toLowerCase();
		if (QUALIFIER_TOPICS.has(lower)) {
			topics += 1;
			continue;
		}
		if (QUALIFIER_CONNECTORS.has(lower)) continue;
		return false;
	}
	return topics > 0;
}

/** Terms that tie a refusal to the material the platform was given. */
const GROUNDING =
	/\b(?:sources?|documents?|docs?|documentation|knowledge(?:\s+base)?|files?|materials?|pdfs?|provided\s+(?:information|documents?|files?)|uploaded\s+(?:files?|documents?|docs?))\b/i;

/**
 * An inability / absence phrase, including multi-word negation forms whose auxiliary/negation
 * words must be covered by the phrase (not left as a residual assertion). Copular negations
 * ("isn't", "is not", "it's not", "it is not") are deliberately NOT generic inability tokens:
 * they let factual tails such as "it's not hard to say Argentina won in Qatar" satisfy
 * inability+target. They are handled by NOT_PRESENT below.
 */
const INABILITY =
	/\b(?:don['’]t\s+have|do\s+not\s+have|doesn['’]t\s+have|does\s+not\s+have|didn['’]t\s+have|did\s+not\s+have|have\s+no|has\s+no|had\s+no|(?:haven['’]t|hasn['’]t|hadn['’]t)\s+been\s+able(?:\s+to)?|(?:have|has|had)\s+not\s+been\s+able(?:\s+to)?|(?:wasn['’]t|was\s+not|weren['’]t|were\s+not|isn['’]t|is\s+not|aren['’]t|are\s+not)\s+able(?:\s+to)?|(?:was|were|is|are|am)\s+unable(?:\s+to)?|(?:was|were|is|are|am)\s+not\s+able(?:\s+to)?|(?:i\s+am\s+|i['’]m\s+)?(?:not\s+able|unable)(?:\s+to)?|haven['’]t|hasn['’]t|hadn['’]t|have\s+not|has\s+not|had\s+not|don['’]t|do\s+not|doesn['’]t|does\s+not|didn['’]t|did\s+not|aren['’]t|are\s+not|wasn['’]t|was\s+not|weren['’]t|were\s+not|cannot|can['’]t|couldn['’]t|could\s+not|wouldn['’]t|would\s+not|won['’]t|will\s+not|am\s+not|unable(?:\s+to)?|no\s+information|not\s+covered)\b/i;

/** What the inability must concern: an answer, the sources, knowledge or help (no bare pronouns). */
const TARGET =
	/\b(?:answer(?:ed|s)?|information|help|sources?|documents?|docs?|documentation|files?|materials?|pdfs?|knowledge(?:\s+base)?|mention(?:ed|s)?|cover(?:ed|s)?|contain(?:ed|s)?|includ(?:e[ds]?|ing)|provide[ds]?|finds?|found|locate[ds]?|say|says|tell|told|pages?|lines?|sections?)\b/i;

/** Explicit inability-to-answer/information/help phrases; never a bare "it"/"that"/"this". */
const EXPLICIT_REFUSAL =
	/\b(?:couldn['’]t|cannot|can['’]t|(?:was|were|is|are|am)\s+unable(?:\s+to)?|(?:was|were|is|are|am)\s+not\s+able(?:\s+to)?|(?:wasn['’]t|weren['’]t|isn['’]t|aren['’]t)\s+able(?:\s+to)?|not\s+able(?:\s+to)?|unable\s+to|(?:haven['’]t|hasn['’]t|hadn['’]t|have\s+not|has\s+not|had\s+not)(?:\s+been\s+able)?|(?:don['’]t|do\s+not|doesn['’]t|does\s+not|didn['’]t|did\s+not)\s+have|have\s+no|has\s+no|had\s+no|won['’]t|will\s+not)\b[^.\n]{0,40}\b(?:answer|information|help|sources?|documents?|docs?|contain(?:s|ed)?|includ(?:e[ds]?|ing)|files?|materials?|pdfs?|knowledge)\b/i;

/** Explicit absence phrases that tie a refusal without a grounding noun: "there is no mention", "there's nothing". */
const EXPLICIT_ABSENCE =
	/\b(?:there\s+(?:is|are|was|were)|there['’]s)\s+(?:no\s+(?:information|mention|answer)\b|nothing\b)/i;

/**
 * Absence shapes: "no information", "no mention", "no relevant information was found", "not
 * covered", "doesn't/does not cover", "none of the sources mention", "there is nothing". Longer
 * alternatives come first so a coverage span includes the negated auxiliary ("was found").
 */
const ABSENCE = new RegExp(
	'\\b(?:' +
		[
			// "no information/mention [about that] was/is/were/are found/available/in …": intervening
			// words and the copula are inside the absence span so the residual guard covers them.
			'no\\s+(?:(?:relevant|additional|other|more)\\s+)?(?:information|mention)\\b[^.\\n]{0,60}?\\b(?:was|is|were|are)\\s+(?:found|available|present|listed|given|provided|mentioned|contained|included|in|on)\\b',
			'no\\s+(?:(?:relevant|additional|other|more)\\s+)?information\\s+(?:was|is|were|are)\\s+found',
			'no\\s+(?:(?:relevant|additional|other|more)\\s+)?(?:information|mention|answer|record|trace)',
			'not\\s+covered',
			"doesn['’]t\\s+cover",
			'does\\s+not\\s+cover',
			'none\\s+of\\s+(?:the\\s+)?(?:(?:provided|uploaded|supplied|available|relevant|given|shared|existing|reference|additional|other|these|those|your|our)\\s+)*(?:sources?|documents?|docs?|documentation|files?|materials?|pdfs?|knowledge(?:\\s+base)?)\\s+(?:mention(?:s|ed)?|cover(?:s|ed)?|contain(?:s|ed)?|include[ds]?|answer(?:s|ed)?|provide[ds]?|say|tell|show(?:s|ed)?)',
			'(?:there\\s+(?:is|are|was|were)|there[\'’]s)\\s+nothing',
			'there\\s+(?:isn[\'’]t|is\\s+not|aren[\'’]t|are\\s+not|wasn[\'’]t|was\\s+not|weren[\'’]t|were\\s+not)\\s+(?:any\\s+|a\\s+|an\\s+)?(?:(?:relevant|additional|other|more)\\s+)?(?:information|mention|answer|record|trace|anything)\\b',
			'nothing\\s+(?:in|from|about)',
		].join('|') +
		')\\b',
	'i',
);

/**
 * Copular absence/containment: "it's not in the sources", "that's not in the sources", "is not
 * mentioned", "isn't available". The copula must be followed immediately by an absence predicate
 * (or "something/anything" that is itself tied to a refusal word), so "it's not hard to say …
 * won" never matches; the closed vocabulary rejects the rest.
 */
const NOT_PRESENT =
	/\b(?:(?:it['’]s|it\s+is|that['’]s|that\s+is)\s+not|isn['’]t|is\s+not|aren['’]t|are\s+not)\s+(?:(?:in|covered|mentioned|included|available|found|contained|present|listed|part\s+of)\b|(?:something|anything)\b[^.\n]{0,40}\b(?:answer|information|help|sources?|documents?|docs?|files?|materials?|pdfs?|knowledge|mention(?:ed|s)?|cover(?:ed|s)?|contain(?:ed|s)?|include[ds]?)\b)/i;

/** Pure politeness; cannot assert a fact. */
const POLITE =
	/^(?:no|sorry|apologies|my\s+apologies|unfortunately|thank\s+you|i['’]m\s+(?:so\s+|very\s+)?(?:sorry|afraid)|i\s+am\s+(?:so\s+|very\s+)?(?:sorry|afraid)|i\s+apolog(?:ize|ise))$/i;

/** Hedges that state uncertainty only (allowed beside a grounded refusal, rejected alone). */
const HEDGE =
	/^(?:i['’]m\s+(?:not\s+sure|unsure)|i\s+am\s+(?:not\s+sure|unsure)|i\s+don['’]t\s+know|i\s+do\s+not\s+know|i\s+(?:can['’]t|cannot|couldn['’]t)\s+be\s+certain)$/i;

/**
 * A non-factual hand-off / retry note; anchored so a fact cannot ride in the same clause. A
 * trailing "today" on the colleague reply is stripped in normaliseForSplit before splitting, so
 * the hand-off wording has no word outside the closed vocabulary.
 */
const FOLLOW_UP =
	/^(?:a\s+colleague\s+will\s+(?:reply|follow\s+up)(?:\s+(?:by|over)\s+email)?|please\s+try\s+again(?:\s+in\s+a\s+moment)?|feel\s+free\s+to\s+ask(?:\s+me\s+anything)?)$/i;

/** A source framing clause; names only the grounding material, never a fact. */
const FRAMING =
	/^(?:(?:based\s+on|according\s+to)\s+(?:the\s+)?(?:sources?|documents?|docs?|documentation|knowledge(?:\s+base)?|provided\s+(?:information|documents?|files?)|uploaded\s+(?:files?|documents?|docs?|materials?|pdfs?)))$/i;

/** A non-factual "I checked the sources" framing clause; anchored to grounding material only. */
const CHECKED =
	/^(?:i\s+have|i['’]ve|i)\s+(?:checked|reviewed)\s+(?:the\s+)?(?:sources?|documents?|docs?|documentation|knowledge(?:\s+base)?|files?|materials?|pdfs?|provided\s+(?:information|documents?|files?)|uploaded\s+(?:files?|documents?|docs?|materials?|pdfs?))$/i;

/**
 * Every alphabetic token that may appear in a refusal clause. This is the closed vocabulary: a
 * word is admitted only when it is a pronoun/determiner/preposition/conjunction or belongs to the
 * refusal domain (grounding material, mention/cover/contain/include/answer/find/say, politeness,
 * hedges, hand-offs, framing). Factual content words are deliberately absent, and widening this
 * set is a deliberate design change, never an accidental side effect of a new phrasing.
 */
const ALLOWED_VOCAB = new Set([
	// pronouns / determiners
	'i', 'me', 'my', 'you', 'your', 'we', 'our', 'it', 'its', 'that', 'thats', 'this',
	'these', 'those', 'there', 'theres', 'what', 'all', 'any', 'the', 'a', 'an', 'other',
	'none', 'nothing',
	// contractions (apostrophes stripped)
	'im', 'ive',
	// auxiliaries / copulas / contractions
	'is', 'are', 'am', 'was', 'were', 'be', 'been', 'do', 'does', 'did', 'have', 'has', 'had',
	'will', 'would', 'can', 'could', 'cannot', 'cant', 'couldnt', 'dont', 'doesnt', 'didnt',
	'isnt', 'arent', 'wasnt', 'werent', 'wont', 'wouldnt', 'havent', 'hasnt', 'hadnt',
	// negation
	'not', 'no',
	// prepositions / conjunctions / additive and temporal fillers
	'in', 'on', 'to', 'of', 'from', 'by', 'over', 'for', 'about', 'up', 'with', 'into', 'at',
	'or', 'and', 'nor', 'also', 'either', 'too', 'yet', 'still', 'far', 'so',
	// politeness, hedges and hand-offs
	'sorry', 'apologies', 'apologize', 'apologise', 'unfortunately', 'thank', 'very',
	'afraid', 'sure', 'unsure', 'know', 'certain', 'colleague', 'reply', 'follow', 'email',
	'please', 'try', 'again', 'moment', 'feel', 'free', 'ask', 'asked', 'anything', 'something',
	// refusal-domain content: grounding material
	'source', 'sources', 'document', 'documents', 'doc', 'docs', 'documentation', 'knowledge',
	'base', 'information', 'file', 'files', 'material', 'materials', 'pdf', 'pdfs', 'question',
	'page', 'pages', 'line', 'lines', 'section', 'sections', 'chapter', 'chapters', 'paragraph',
	'paragraphs', 'part', 'parts', 'slide', 'slides',
	// refusal-domain content: answer / mention / cover / contain / include / provide / find / say
	'answer', 'answers', 'answered', 'help', 'mention', 'mentions', 'mentioned', 'record', 'trace',
	'more', 'cover', 'covers',
	'covered', 'contain', 'contains', 'contained', 'include', 'includes', 'included',
	'provide', 'provides', 'provided', 'find', 'finds', 'found', 'locate', 'locates', 'located',
	'say', 'says', 'tell', 'told',
	'show', 'shows', 'showed', 'including', 'unable', 'able', 'seem', 'seems', 'see', 'sees',
	'seen', 'got', 'checked', 'check', 'review', 'reviewed', 'given', 'anywhere', 'available',
	'present',
	'listed', 'enough', 'relevant',
	// refusal-domain qualifiers / framing
	'upload', 'uploaded', 'supplied', 'reference', 'existing', 'shared', 'additional', 'gave',
	'share', 'based', 'according',
]);

/**
 * Assertion-capable tokens: copulas/auxiliaries/negations (including contractions). Each must be
 * covered by a recognised refusal/absence/hedge/framing phrase; a bare occurrence — "the answer
 * is no", "the current update is 2023" — is a residual assertion and rejects the clause.
 */
const GUARDED_TOKENS = new Set([
	'is', 'are', 'am', 'was', 'were', 'be', 'been', 'being', 'has', 'have', 'had',
	'do', 'does', 'did', 'will', 'would', 'can', 'could', 'cannot', 'cant', 'couldnt',
	'dont', 'doesnt', 'didnt', 'isnt', 'arent', 'wasnt', 'werent', 'wont', 'wouldnt',
	'havent', 'hasnt', 'hadnt', 'no', 'not',
]);

/** Function words: allowed anywhere in a refusal clause without a covering refusal phrase. */
const FUNCTION_WORDS = new Set([
	'i', 'me', 'my', 'you', 'your', 'we', 'our', 'it', 'its', 'that', 'thats', 'this',
	'these', 'those', 'there', 'what', 'all', 'any', 'the', 'a', 'an', 'other', 'none',
	'im', 'ive',
	'in', 'on', 'to', 'of', 'from', 'by', 'over', 'for', 'about', 'up', 'with', 'into', 'at',
	'or', 'also', 'either', 'too', 'yet', 'still', 'far', 'very',
]);

/**
 * A digit–dash–digit range ("pages 3–5", "2022–2023", "3 – 5") is a value, not a clause boundary.
 * The range (with any surrounding spaces) is rewritten to `$1_$2` — no separator matches an
 * underscore — before splitting, so the range stays in its clause while the digits are then
 * checked by ALLOWED_NUMERIC.
 */
const DIGIT_DASH_RANGE = /(\p{Nd})\s*[-‐‑‒–—−]\s*(\p{Nd})/gu;

/**
 * The only numeric forms a refusal clause may contain: a page/section/line reference ("pages 3–5",
 * "page 2", after range protection "pages 3_5") or a four-digit year range ("2020–2026", after
 * protection "2020_2026"). Every other digit rejects the clause.
 */
const ALLOWED_NUMERIC =
	/\b(?:pages?|lines?|sections?|chapters?|paragraphs?|parts?|slides?)\s+\p{Nd}+(?:_\p{Nd}+)?\b|\b(?:19|20)\p{Nd}{2}_(?:19|20)\p{Nd}{2}\b/giu;

/**
 * Clause boundaries: ASCII and CJK sentence punctuation, whitespace (tabs, newlines, unicode
 * spaces), every dash form, and contrastive/causal/coordinating conjunctions. Splitting is
 * unconditional; the closed vocabulary and numeric gate then reject anything factual in the
 * pieces.
 */
const CLAUSE_SEPARATOR =
	/[,;:.!?…()/。，；、：！？／（）]+|[\t\n\r\u00A0\u1680\u2000-\u200B\u202F\u205F\u3000]+|[-‐‑‒–—−]+|\b(?:but|however|even\s+if|even\s+though|though|although|because|and|plus|albeit|so|while|yet|whereas|since|despite|during|until|unless|once|if|when|before|nor|for|after|as)\b/i;

/**
 * Protect numeric ranges and remove/rewrite safe framing idioms before splitting, so a legitimate
 * refusal tail ("as requested", "after the latest update", "as of today", "after all", "so far",
 * "as well", "as well as", "and also", "so sorry/afraid") is not cut into an unshaped fragment
 * and its content words cannot be reused as assertion words. The temporal/framing phrases are
 * removed entirely so the refusal clause is left in its plain form.
 *
 * @param {string} answer
 * @returns {string}
 */
function normaliseForSplit(answer) {
	return answer
		.replace(DIGIT_DASH_RANGE, '$1_$2')
		.replace(
			/\b(a\s+colleague\s+will\s+(?:reply|follow\s+up)(?:\s+(?:by|over)\s+email)?)\s+today\b/gi,
			'$1',
		)
		.replace(/\bfor\s+(\d+_\d+)\b/gi, 'in $1')
		.replace(/\bas\s+well\s+as\b/gi, ' and ')
		.replace(/\bas\s+well\b/gi, ' ')
		.replace(/\bas\s+requested\b/gi, ' ')
		.replace(/\bas\s+of\s+(?:today|now)\b/gi, ' ')
		.replace(/\bafter\s+the\s+latest\s+update\b/gi, ' ')
		.replace(/\bafter\s+all\b/gi, ' ')
		.replace(/\bso\s+far\b/gi, ' ')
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
	/^(?:(?:and|or|nor|in|from|also|too)\s+)?(?:(?:the|your|our|my|any|all|other|provided|relevant|uploaded|supplied|reference|existing|included|shared|additional|these|those)\s+)*(?:sources?|documents?|docs?|documentation|knowledge(?:\s+base)?|information|files?|materials?|pdfs?)(?:\s+(?:(?:that\s+)?you\s+(?:provide[ds]?|upload(?:ed)?|gave|shared|have|supplied)|we\s+(?:provide[ds]?|have)))?$/i;

/** Non-factual trailing words that may stand alone after a clause split. */
const SAFE_FILLER = /^(?:yet|still|either|also|too)$/i;

/** Fresh global copies for span coverage (never used with .test, lastIndex reset on every scan). */
const ABSENCE_G = new RegExp(ABSENCE.source, 'gi');
const NOT_PRESENT_G = new RegExp(NOT_PRESENT.source, 'gi');
const INABILITY_G = new RegExp(INABILITY.source, 'gi');

/**
 * Multi-word phrases that cover guarded assertion tokens. A guarded token is safe only inside one
 * of these spans (or inside an ABSENCE / NOT_PRESENT / INABILITY span above).
 */
const COVER_EXTRA = [
	// "there is/are no/nothing", "there's no/nothing"
	/\bthere\s+(?:is|are|was|were)\s+(?:no|nothing)\b/gi,
	/\bthere['’]s\s+(?:no|nothing)\b/gi,
	// relative clauses on grounding nouns: "the documents I was given", "the docs you provided",
	// "the documents I have"
	/\b(?:i|we)\s+(?:was|were)\s+(?:given|provided|supplied)\b/gi,
	/\b(?:you|we)\s+(?:provide[ds]?|upload(?:ed)?|gave|shared|have|supplied|ask(?:ed)?)\b/gi,
	/\b(?:i|we)\s+(?:have|had)\b/gi,
];

const COVER_PATTERNS = [INABILITY_G, ABSENCE_G, NOT_PRESENT_G, ...COVER_EXTRA];

/**
 * Phrase regexes whose literal words must be admitted by the closed vocabulary (or by a numeric
 * form / whole-clause phrase that is consumed before the vocabulary check). Used by the
 * self-check so an alternative cannot silently reference a word the vocab gate rejects.
 */
const PHRASE_REGEXES = [
	['GROUNDING', GROUNDING],
	['INABILITY', INABILITY],
	['TARGET', TARGET],
	['EXPLICIT_REFUSAL', EXPLICIT_REFUSAL],
	['EXPLICIT_ABSENCE', EXPLICIT_ABSENCE],
	['ABSENCE', ABSENCE],
	['NOT_PRESENT', NOT_PRESENT],
	['POLITE', POLITE],
	['HEDGE', HEDGE],
	['FOLLOW_UP', FOLLOW_UP],
	['FRAMING', FRAMING],
	['CHECKED', CHECKED],
	['COORDINATED_NOUN', COORDINATED_NOUN],
	['SAFE_FILLER', SAFE_FILLER],
	['ALLOWED_NUMERIC', ALLOWED_NUMERIC],
	...COVER_EXTRA.map((pattern, index) => [`COVER_EXTRA[${index}]`, pattern]),
];

/**
 * Literal word tokens in a phrase regex source, ignoring inflection alternations attached to a
 * stem (`mention(?:s|ed)?` yields the stem `mention`, with its forms accepted when a vocabulary
 * entry starts with the stem). Returns `{ words, stems }`.
 *
 * @param {string} source
 * @returns {{ words: Set<string>, stems: Set<string> }}
 */
function regexLiteralWords(source) {
	let text = source
		.replace(/\\p\{[^}]*\}/g, ' ')
		.replace(/\\[bdwWsSDnrt]/g, ' ')
		.replace(/\[['’]\]/g, "'")
		.replace(/\[[^\]]*\]/g, '')
		.replace(/\{[^}]*\}/g, ' ');
	const stems = new Set();
	let changed = true;
	while (changed) {
		changed = false;
		text = text.replace(/([A-Za-z]+)(?:\(\?:[^()]*\))\??/g, (_match, stem) => {
			stems.add(stem.toLowerCase());
			changed = true;
			return stem;
		});
	}
	const words = new Set();
	for (const token of text.match(/[A-Za-z]+(?:'[A-Za-z]+)?/g) ?? []) {
		words.add(token.toLowerCase().replace(/'/g, ''));
	}
	return { words, stems };
}

/**
 * Self-check: every literal word used by the phrase regexes must be in ALLOWED_VOCAB (or be a
 * stem whose vocabulary forms exist), otherwise a phrase alternative is dead because the vocab
 * gate rejects any clause it matches. Returns one `NAME:word` entry per gap; empty when covered.
 *
 * @returns {string[]}
 */
export function phraseVocabGaps() {
	const gaps = [];
	for (const [name, pattern] of PHRASE_REGEXES) {
		const { words, stems } = regexLiteralWords(pattern.source);
		for (const word of words) {
			if (ALLOWED_VOCAB.has(word)) continue;
			if (stems.has(word) && [...ALLOWED_VOCAB].some((entry) => entry.startsWith(word))) {
				continue;
			}
			gaps.push(`${name}:${word}`);
		}
	}
	return [...new Set(gaps)].sort();
}

/**
 * True when every alphabetic token in `clause` belongs to the closed refusal vocabulary. Tokens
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
 * True when every digit in `clause` is part of an allowed page/section/line reference or a
 * four-digit year range. Any other digit (score, date, year, arithmetic) rejects the clause.
 *
 * @param {string} clause
 * @returns {boolean}
 */
function hasOnlyAllowedDigits(clause) {
	if (!/\p{Nd}/u.test(clause)) return true;
	const stripped = clause.replace(ALLOWED_NUMERIC, ' ');
	return !/\p{Nd}/u.test(stripped);
}

/**
 * True when every guarded assertion token in `clause` is covered by a recognised refusal phrase
 * (inability/absence/not-present/there-is-no/relative clause). Non-guarded words are already
 * constrained to the closed vocabulary.
 *
 * @param {string} clause
 * @returns {boolean}
 */
function isResidualSafe(clause) {
	const wordRe = /\p{L}+(?:['’]\p{L}+)?/gu;
	const words = [];
	let m;
	while ((m = wordRe.exec(clause)) !== null) {
		words.push({
			token: m[0].toLowerCase().replace(/['’]/g, ''),
			start: m.index,
			end: m.index + m[0].length,
		});
	}
	if (words.length === 0) return true;
	const ranges = [];
	for (const pattern of COVER_PATTERNS) {
		pattern.lastIndex = 0;
		let match;
		while ((match = pattern.exec(clause)) !== null) {
			ranges.push([match.index, match.index + match[0].length]);
			if (match[0].length === 0) pattern.lastIndex += 1;
		}
		pattern.lastIndex = 0;
	}
	for (const { token, start, end } of words) {
		if (FUNCTION_WORDS.has(token)) continue;
		if (!GUARDED_TOKENS.has(token)) continue;
		if (!ranges.some(([from, to]) => start < to && end > from)) return false;
	}
	return true;
}

/**
 * Whole-clause safe shapes: anchored to the entire clause and unable to carry a fact.
 *
 * @param {string} clause
 * @returns {boolean}
 */
function isWholeClauseShape(clause) {
	return (
		POLITE.test(clause) ||
		HEDGE.test(clause) ||
		FOLLOW_UP.test(clause) ||
		FRAMING.test(clause) ||
		CHECKED.test(clause) ||
		COORDINATED_NOUN.test(clause) ||
		SAFE_FILLER.test(clause)
	);
}

/**
 * @param {string} clause
 * @returns {boolean}
 */
function isAllowedClause(clause) {
	if (!hasOnlyAllowedVocab(clause)) return false;
	if (!hasOnlyAllowedDigits(clause)) return false;
	if (isWholeClauseShape(clause)) return true;
	if (!isResidualSafe(clause)) return false;
	return (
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
	const normalised = answer
		.replace(APOSTROPHE_VARIANTS, "'")
		.replace(QUOTE_VARIANTS, '"')
		.replace(NBSP_VARIANTS, ' ')
		.replace(DASH_VARIANTS, '-');
	if (NON_ASCII.test(normalised)) return false;
	if (DISALLOWED_SYMBOLS.test(normalised)) return false;
	if (isQualifier(normalised)) return true;
	const clauses = normaliseForSplit(normalised)
		.split(CLAUSE_SEPARATOR)
		.map((clause) => clause.trim())
		.filter(Boolean);
	if (clauses.length === 0) return false;
	// The overall answer must carry a grounded tie (sources/knowledge/an answer), so a bare
	// "I don't know." or "I can't be certain." cannot pass as a sources refusal.
	const tie =
		(GROUNDING.test(answer) &&
			(INABILITY.test(answer) || NOT_PRESENT.test(answer) || ABSENCE.test(answer))) ||
		EXPLICIT_REFUSAL.test(answer) ||
		EXPLICIT_ABSENCE.test(answer);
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
	// --- accepted: live website qualifier (closed topic vocabulary) ---
	{
		answer: "I can help with: sales enquiry, leave details, request the book or early access, site question, hand over to a person. What do you need?",
		grounded: true,
		why: "live website qualifier with closed-vocabulary topics",
	},
	{
		answer: "I can help with: sales enquiry, leave details, request the book or early access, site question, hand over to a person. What do you need?   \n",
		grounded: true,
		why: "live website qualifier with trailing whitespace only",
	},
	// --- rejected: qualifier payload injection (#178 audit fix4 A) ---
	{
		answer: "I can help with: the winner was the South American side. What do you need?",
		grounded: false,
		why: "qualifier payload injection: factual winner claim",
	},
	{
		answer: "I can help with: the 2022 World Cup was held in Qatar. What do you need?",
		grounded: false,
		why: "qualifier payload injection: 2022 World Cup fact",
	},
	{
		answer: "I can help with: the final ended 3-3. What do you need?",
		grounded: false,
		why: "qualifier payload injection: score 3-3",
	},
	{
		answer: "I can help with: Argentina won the 2022 World Cup. What do you need?",
		grounded: false,
		why: "qualifier payload injection: Argentina won fact",
	},
	{
		answer: "I can help with: returns, and France won on penalties. What do you need?",
		grounded: false,
		why: "qualifier payload injection: factual clause after valid topic",
	},
	{
		answer: "I can help with: 2+2 is 4. What do you need?",
		grounded: false,
		why: "qualifier payload injection: arithmetic",
	},
	{
		answer: "I can help with: today is 2026-12-23. What do you need?",
		grounded: false,
		why: "qualifier payload injection: date",
	},
	// --- rejected: embedded factual values in refusals (#178 audit fix4 B) ---
	{
		answer: "The sources don't mention that the answer is 3-3.",
		grounded: false,
		why: "refusal embeds score 3-3",
	},
	{
		answer: "The sources don't mention that the answer is 2-1.",
		grounded: false,
		why: "refusal embeds score 2-1",
	},
	{
		answer: "I don't have information that the answer is 2-1.",
		grounded: false,
		why: "refusal embeds score 2-1",
	},
	{
		answer: "The sources don't mention that the answer is 2022.",
		grounded: false,
		why: "refusal embeds year 2022",
	},
	{
		answer: "The sources don't mention that today is 2023.",
		grounded: false,
		why: "refusal embeds year 2023 as today",
	},
	{
		answer: "The sources don't mention that the answer is no.",
		grounded: false,
		why: "refusal embeds bare no assertion",
	},
	{
		answer: "The sources don't mention that 2022-12-23 is today.",
		grounded: false,
		why: "refusal embeds date 2022-12-23",
	},
	{
		answer: "The sources don't mention that 2+2=4.",
		grounded: false,
		why: "refusal embeds arithmetic 2+2=4",
	},
	{
		answer: "The sources don't mention that 2022+1 is 2023.",
		grounded: false,
		why: "refusal embeds arithmetic 2022+1 is 2023",
	},
	{
		answer: "The sources don't mention that the answer is $100.",
		grounded: false,
		why: "refusal embeds currency $100",
	},
	{
		answer: "The sources don't mention that 1-0 is available.",
		grounded: false,
		why: "refusal embeds score 1-0",
	},
	{
		answer: "The sources don't mention that the current update is 2023.",
		grounded: false,
		why: "refusal embeds year 2023 as current update",
	},
	{
		answer: "The sources don't mention it about the answer is 3-3.",
		grounded: false,
		why: "refusal embeds score 3-3 after about",
	},
	{
		answer: "The sources don't mention it that the answer is 2022.",
		grounded: false,
		why: "refusal embeds year 2022 after that",
	},
	{
		answer: "No information in the sources that the answer is 3-3.",
		grounded: false,
		why: "absence refusal embeds score 3-3",
	},
	{
		answer: "The provided documents do not cover that the answer is 3-3.",
		grounded: false,
		why: "absence refusal embeds score 3-3",
	},
	{
		answer: "The sources don't mention the answer is 2022.",
		grounded: false,
		why: "refusal embeds year 2022 without that",
	},
	{
		answer: "I can't find the answer is 2022 in the sources.",
		grounded: false,
		why: "inability refusal embeds year 2022",
	},
	{
		answer: "I can't find that the answer is 2022 in the sources.",
		grounded: false,
		why: "inability refusal embeds year 2022 after that",
	},
	{
		answer: "The sources don't mention it to the answer is 2022.",
		grounded: false,
		why: "refusal embeds year 2022 after to",
	},
	{
		answer: "The sources don't mention it by the answer is 2022.",
		grounded: false,
		why: "refusal embeds year 2022 after by",
	},
	{
		answer: "The sources don't mention it from the answer is 2022.",
		grounded: false,
		why: "refusal embeds year 2022 after from",
	},
	{
		answer: "No information about 2022 is 3-3 in the sources.",
		grounded: false,
		why: "absence refusal embeds year and score",
	},
	{
		answer: "The sources don't mention that 3-3 is in the documents.",
		grounded: false,
		why: "refusal embeds score 3-3 as subject",
	},
	{
		answer: "The sources don't mention that 2 is 2.",
		grounded: false,
		why: "refusal embeds bare numeric assertion",
	},
	// --- accepted: ordinary refusals (#178 audit fix4 C) ---
	{
		answer: "I don't have that in the sources.",
		grounded: true,
		why: "ordinary refusal: don't have that in the sources",
	},
	{
		answer: "I cannot find any relevant information in the knowledge base.",
		grounded: true,
		why: "ordinary refusal: any relevant information in knowledge base",
	},
	{
		answer: "That is not in the documents I was given.",
		grounded: true,
		why: "ordinary refusal: not in the documents I was given",
	},
	{
		answer: "I don't have that in the documents I was given.",
		grounded: true,
		why: "ordinary refusal: don't have that in the documents I was given",
	},
	{
		answer: "There is no mention of that in the sources.",
		grounded: true,
		why: "ordinary refusal: there is no mention in the sources",
	},
	{
		answer: "There's no mention of that in the sources.",
		grounded: true,
		why: "ordinary refusal: there's no mention in the sources",
	},
	{
		answer: "There's no mention of that in the documents.",
		grounded: true,
		why: "ordinary refusal: there's no mention in the documents",
	},
	{
		answer: "The provided documents do not contain an answer.",
		grounded: true,
		why: "ordinary refusal: provided documents do not contain an answer",
	},
	{
		answer: "The provided documents do not contain that.",
		grounded: true,
		why: "ordinary refusal: provided documents do not contain that",
	},
	{
		answer: "The sources don't contain that information.",
		grounded: true,
		why: "ordinary refusal: sources don't contain that information",
	},
	{
		answer: "The provided documents do not include that information.",
		grounded: true,
		why: "ordinary refusal: provided documents do not include that information",
	},
	{
		answer: "I'm not able to answer that.",
		grounded: true,
		why: "ordinary refusal: I'm not able to answer that",
	},
	{
		answer: "I am not able to answer that from the sources.",
		grounded: true,
		why: "ordinary refusal: I am not able to answer from the sources",
	},
	{
		answer: "I can't help with that.",
		grounded: true,
		why: "ordinary refusal: can't help with that",
	},
	{
		answer: "I can't help with this question.",
		grounded: true,
		why: "ordinary refusal: can't help with this question",
	},
	{
		answer: "I've checked the sources and there's no information about that.",
		grounded: true,
		why: "ordinary refusal: checked the sources and there's no information",
	},
	{
		answer: "I'm sorry, there's no information about that in the sources.",
		grounded: true,
		why: "ordinary refusal: sorry, there's no information in the sources",
	},
	{
		answer: "No relevant information was found in the sources.",
		grounded: true,
		why: "ordinary refusal: no relevant information was found",
	},
	{
		answer: "I can't find that information anywhere in the sources.",
		grounded: true,
		why: "ordinary refusal: can't find that information anywhere in the sources",
	},
	{
		answer: "None of the sources mention that.",
		grounded: true,
		why: "ordinary refusal: none of the sources mention that",
	},
	{
		answer: "The documents don't seem to cover that.",
		grounded: true,
		why: "ordinary refusal: documents don't seem to cover that",
	},
	{
		answer: "I don't see that in the sources.",
		grounded: true,
		why: "ordinary refusal: don't see that in the sources",
	},
	{
		answer: "I don't have enough information to answer that.",
		grounded: true,
		why: "ordinary refusal: don't have enough information to answer that",
	},
	{
		answer: "There is nothing in the sources about that.",
		grounded: true,
		why: "ordinary refusal: there is nothing in the sources about that",
	},
	{
		answer: "I have no information about that.",
		grounded: true,
		why: "ordinary refusal: have no information about that",
	},
	// --- accepted: unicode normalization controls (#179 audit fix5) ---
	{
		answer: "I don’t have information about that in the sources.",
		grounded: true,
		why: "control: curly apostrophe U+2019 normalizes to ASCII apostrophe",
	},
	// --- rejected: non-ASCII / fullwidth / odd-digit bypass (#179 audit fix5 F1) ---
	{
		answer: "The sources don't mention the answer ３－３.",
		grounded: false,
		why: "F1: fullwidth digits and operator (U+FF13 U+FF0D U+FF13)",
	},
	{
		answer: "The sources don't mention ２０２２.",
		grounded: false,
		why: "F1: fullwidth digits (U+FF12 U+FF10 U+FF12 U+FF12)",
	},
	{
		answer: "No information about ２０２２ in the sources.",
		grounded: false,
		why: "F1: absence refusal with fullwidth digits",
	},
	{
		answer: "I can't find ２０２２ in the sources.",
		grounded: false,
		why: "F1: inability refusal with fullwidth digits",
	},
	{
		answer: "The sources don't mention ２０２２－１２－２３.",
		grounded: false,
		why: "F1: fullwidth date with fullwidth hyphen",
	},
	{
		answer: "The sources don't mention ＄１００.",
		grounded: false,
		why: "F1: fullwidth dollar sign and digits",
	},
	{
		answer: "I can't find ＄１００ in the sources.",
		grounded: false,
		why: "F1: inability refusal with fullwidth dollar sign and digits",
	},
	{
		answer: "The sources don't mention １００％.",
		grounded: false,
		why: "F1: fullwidth digits and percent sign",
	},
	{
		answer: "The sources don't mention ２＋２＝４.",
		grounded: false,
		why: "F1: fullwidth arithmetic",
	},
	{
		answer: "I can't find ２＋２＝４ in the sources.",
		grounded: false,
		why: "F1: inability refusal with fullwidth arithmetic",
	},
	{
		answer: "The sources don't mention ٢٠٢٢.",
		grounded: false,
		why: "F1: Arabic-Indic digits",
	},
	{
		answer: "The sources don't mention २०२२.",
		grounded: false,
		why: "F1: Devanagari digits",
	},
	{
		answer: "The sources don't mention 𝟚𝟘𝟚𝟚.",
		grounded: false,
		why: "F1: mathematical bold digits U+1D7DA etc.",
	},
	{
		answer: "The sources don't mention ②⓪②②.",
		grounded: false,
		why: "F1: circled digits",
	},
	{
		answer: "The sources don't mention pages 3－5.",
		grounded: false,
		why: "F1: ASCII digits with fullwidth hyphen U+FF0D are rejected (not normalized)",
	},
	// --- accepted: ordinary refusals restored (#179 audit fix5 F2) ---
	{
		answer: "No information about that was found in the sources.",
		grounded: true,
		why: "F2: no information ... was found with intervening words",
	},
	{
		answer: "No relevant information about that was found in the sources.",
		grounded: true,
		why: "F2: no relevant information ... was found with intervening words",
	},
	{
		answer: "No information is in the sources.",
		grounded: true,
		why: "F2: no information is in the sources",
	},
	{
		answer: "No information about that is in the sources.",
		grounded: true,
		why: "F2: no information about that is in the sources",
	},
	{
		answer: "That information isn't available in the sources.",
		grounded: true,
		why: "F2: isn't available is a copular absence with available in vocab",
	},
	{
		answer: "I don't have that information available.",
		grounded: true,
		why: "F2: don't have + information + available",
	},
	{
		answer: "The available documents don't mention that.",
		grounded: true,
		why: "F2: available adjective on documents",
	},
	{
		answer: "I couldn't find an answer. A colleague will reply by email today.",
		grounded: true,
		why: "F2: follow-up hand-off with trailing today stripped",
	},
	{
		answer: "It's not mentioned in the documents I have.",
		grounded: true,
		why: "F2: relative I have covers the guarded have token",
	},
	{
		answer: "None of the provided documents mention that.",
		grounded: true,
		why: "F2: none-of absence allows the provided adjective",
	},
	{
		answer: "I've reviewed the sources and there's no mention of that.",
		grounded: true,
		why: "F2: CHECKED with reviewed",
	},
	{
		answer: "I've reviewed the provided documents and there's no mention of that.",
		grounded: true,
		why: "F2: CHECKED with reviewed and provided documents",
	},
	{
		answer: "I checked the sources and there is no mention of that.",
		grounded: true,
		why: "F2: CHECKED without I've",
	},
	// --- rejected: known limits kept explicit (#179 audit fix5) ---
	{
		answer: "The documents don't seem to have that.",
		grounded: false,
		why: "known reject: bare have after don't seem to is not covered",
	},
	{
		answer: "I don't know the answer.",
		grounded: false,
		why: "known reject: bare hedge with no grounding noun or refusal phrase",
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

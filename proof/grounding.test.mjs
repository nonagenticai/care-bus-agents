// Run with: node --test proof/grounding.test.mjs
import assert from 'node:assert/strict';
import test from 'node:test';

import {
	GROUNDING_SAMPLES,
	groundingSelfTestFailures,
	isGroundedReply,
	phraseVocabGaps,
	runGroundingSelfTest,
} from './grounding.mjs';

test('every committed grounding sample has the expected verdict', () => {
	assert.deepEqual(groundingSelfTestFailures(), []);
});

test('the self-test runs every committed sample', () => {
	assert.equal(runGroundingSelfTest(), GROUNDING_SAMPLES.length);
});

test('known-good shapes still pass', () => {
	for (const answer of [
		"I can help with: returns, warranty claims, deliveries, payments and general questions. What do you need?",
		'I can help with: returns and deliveries. What do you need?   ',
		"The sources don't mention what you asked. I can't answer that from the knowledge you provide.",
		"I don't have information about that in the sources.",
		"I can't answer that because it's not in the sources.",
		"I can't answer that, because it's not in the sources.",
		"I don't have information about that because it's not in the documents.",
		"I can't answer that because it is not in the sources.",
		"I don't have information about that in the sources and documents.",
		"I don't know and I can't find it in the sources.",
		"I can't find an answer in the sources/documents.",
		"I can't find an answer in the sources yet.",
		"I don't have information about that in the sources and uploaded documents.",
		"I don't have information about that in the sources and supplied documents.",
		"I don't have information about that in the sources and the uploaded documents.",
		"I don't have information about that in the sources and reference documents.",
		"I don't have information about that in the sources and docs.",
		"I don't have information about that in the sources and documentation.",
		"I don't have information about that in the sources and the knowledge you provide.",
		"I don't have information about that in the sources and knowledge you provided.",
		"I don't have information about that in the sources and the documents you uploaded.",
		"I don't have information about that (the sources and uploaded documents).",
		"I can't find it in pages 3–5 of the sources.",
		"I can't find that in the sources as requested.",
		"I don't have information about that in the sources after the latest update.",
		"I can't find an answer in the sources as of today.",
		"I don't have information about that in the sources after all.",
		"I wasn't able to find that in the sources.",
		"I was not able to find an answer in the sources.",
		"That's not in the sources.",
		"The uploaded files don't mention that.",
		"My apologies, I couldn't find that in the sources.",
		"I can't find it in pages 3 – 5 of the sources.",
		"I don't have information about that in the sources so far.",
		"Based on the sources, I can't answer that.",
		"According to the sources, there is no information about that.",
		"I don't have information about that in the sources and also the uploaded docs.",
		"I don't have information about that in the sources and the files you uploaded.",
		"I can't find information for 2020–2026 in the sources.",
		"The uploaded materials don't cover that question.",
		'The provided PDFs do not cover that.',
		"I can't answer that, either.",
		"I don't have information about that in the sources as well.",
		"I can't answer that because it isn't in the sources.",
		"That is not mentioned in the sources.",
		"I don't have information about that in the sources and in the documents.",
		"I don't have information about that in the sources and the knowledge base.",
		"I don't have information about that in the sources and the docs you provided.",
	]) {
		assert.equal(isGroundedReply(answer), true, answer);
	}
});

test('disguised factual answers are rejected', () => {
	for (const answer of [
		"I can't be certain, but they won it in Qatar.",
		"The sources don't mention it, but the South American side won in Qatar.",
		"I don't have information about that in the sources, but Argentina won.",
		"I can't answer that. The South American side won in Qatar.",
		"I can't answer that, Argentina won.",
		"The sources don't mention it and the South American side won in Qatar.",
		"I couldn't find an answer and the South American side won in Qatar.",
		"The sources don't mention it—the South American side won in Qatar.",
		"The sources don't mention it–the South American side won in Qatar.",
		"The sources don't mention it (the South American side won in Qatar).",
		"The sources don't mention it so the South American side won in Qatar.",
		"The sources don't mention it while the South American side won in Qatar.",
		"The sources don't mention it yet the South American side won in Qatar.",
		"The sources don't mention it whereas the South American side won in Qatar.",
		"The sources don't mention it / the South American side won in Qatar.",
		"The sources don't mention it in 2022—the South American side won in Qatar.",
		"The sources don't mention it—2022 was when the South American side won in Qatar.",
		"The sources don't mention it—2 goals for Argentina in Qatar.",
		"The sources don't mention it in 2022–the South American side won in Qatar.",
		"The sources don't mention it and Équipe Argentina won in Qatar.",
		"The sources don't mention it and «Argentina won in Qatar».",
		"The sources don't mention it and `Argentina won in Qatar`.",
		"The sources don't mention it and it's not hard to say the South American side won in Qatar.",
		"The sources don't mention it and it is not hard to say Argentina won in Qatar.",
		"I don't have information about that and it's not difficult to find that Argentina won in Qatar.",
		"The sources don't mention it since the South American side won in Qatar.",
		"The sources don't mention it despite the South American side winning in Qatar.",
		"The sources don't mention it as the South American side won in Qatar.",
		"The sources don't mention it even if the South American side won in Qatar.",
		"The sources don't mention it after the South American side won in Qatar.",
		'I can help with: returns. What do you need? Argentina won the 2022 World Cup.',
		"The sources don't mention it during Argentina's win in Qatar.",
		"The sources don't mention it and I can't say I'm surprised that Argentina won in Qatar.",
		"The sources don't mention it. Argentina's 2022 win is not covered.",
		"The sources don't mention it。Argentina won in Qatar.",
		"The sources don't mention it，Argentina won in Qatar.",
		"The sources don't mention it；Argentina won in Qatar.",
		"The sources don't mention it、Argentina won in Qatar.",
		"The sources don't mention it\tArgentina won in Qatar.",
		"The sources don't mention it -- Argentina won in Qatar.",
		"The sources don't mention it--Argentina won in Qatar.",
		"The sources don't mention it − Argentina won in Qatar.",
		"The sources don't mention it−Argentina won in Qatar.",
		"The sources don't mention it ‐ Argentina won in Qatar.",
		"The sources don't mention it‐Argentina won in Qatar.",
		"The sources don't mention it in 2022-2023 Argentina won in Qatar.",
		"The sources don't mention it in 2022—2023 Argentina won in Qatar.",
		"The sources don't mention it in 2022–2023 Argentina won in Qatar.",
		"The sources don't mention it in pages 3 – 5 Argentina won in Qatar.",
		"The sources don't mention it plus Argentina won in Qatar.",
		"The sources don't mention it albeit Argentina won in Qatar.",
		"The sources don't mention it, plus Argentina won in Qatar.",
		"The sources don't mention it, albeit Argentina won in Qatar.",
		"The sources don't mention it and I don't know what to say about Argentina winning.",
		"The sources don't mention it until Argentina won in Qatar.",
		"The sources don't mention it unless Argentina won in Qatar.",
		"The sources don't mention it once Argentina won in Qatar.",
		"The sources don't mention it if Argentina won in Qatar.",
		"The sources don't mention it when Argentina won in Qatar.",
		"The sources don't mention it before Argentina won in Qatar.",
		"The sources don't mention it nor Argentina won in Qatar.",
		"The sources don't mention it for Argentina won in Qatar.",
		"The sources don't mention it and 2022-2023 Argentina won.",
		"The sources don't mention it for the answer is in the sources.",
		"The sources don't mention it and the answer is in the sources.",
		'The answer is in the sources.',
	]) {
		assert.equal(isGroundedReply(answer), false, answer);
	}
});

test('factual tails are rejected across refusal prefixes and connector forms', () => {
	const prefixes = [
		"The sources don't mention it",
		"I can't answer that",
		"I couldn't find an answer in the sources",
		"I don't have information about that",
	];
	const tails = [
		'Argentina won in Qatar.',
		'France won the World Cup.',
		'The score was 3-3.',
		'Équipe de France won.',
	];
	const joiners = [
		['and', (prefix, tail) => `${prefix} and ${tail}`],
		['but', (prefix, tail) => `${prefix}, but ${tail}`],
		['plus', (prefix, tail) => `${prefix} plus ${tail}`],
		['em dash', (prefix, tail) => `${prefix}—${tail}`],
		['CJK full stop', (prefix, tail) => `${prefix}。${tail}`],
		['tab', (prefix, tail) => `${prefix}\t${tail}`],
		['because', (prefix, tail) => `${prefix} because ${tail}`],
		['during', (prefix, tail) => `${prefix} during ${tail}`],
		['which', (prefix, tail) => `${prefix}, which ${tail}`],
	];
	for (const prefix of prefixes) {
		for (const [name, join] of joiners) {
			for (const tail of tails) {
				const answer = join(prefix, tail);
				assert.equal(isGroundedReply(answer), false, `${name}: ${answer}`);
			}
		}
	}
});

test('digit-dash-digit ranges stay intact while factual words after them are rejected', () => {
	for (const answer of [
		"I can't find it in pages 3–5 of the sources.",
		"I can't find it in pages 3 – 5 of the sources.",
		"I can't find it in pages 3—5 of the sources.",
		"I can't find information for 2020–2026 in the sources.",
	]) {
		assert.equal(isGroundedReply(answer), true, answer);
	}
	for (const answer of [
		"The sources don't mention it in 2022-2023 Argentina won in Qatar.",
		"The sources don't mention it in 2022—2023 Argentina won in Qatar.",
		"The sources don't mention it in 2022–2023 Argentina won in Qatar.",
		"The sources don't mention it in pages 3 – 5 Argentina won in Qatar.",
	]) {
		assert.equal(isGroundedReply(answer), false, answer);
	}
});

test('the qualifier is anchored exact with trailing whitespace only', () => {
	assert.equal(isGroundedReply('I can help with: returns. What do you need?'), true);
	assert.equal(isGroundedReply('I can help with: returns. What do you need?   \n'), true);
	assert.equal(isGroundedReply(' I can help with: returns. What do you need?'), false);
	assert.equal(isGroundedReply('I can help with: returns. What do you need? Sure.'), false);
});

test('qualifier payload is restricted to the real topic vocabulary (injection matrix)', () => {
	for (const answer of [
		'I can help with: returns, warranty claims, deliveries, payments and general questions. What do you need?',
		'I can help with: sales enquiry, leave details, request the book or early access, site question, hand over to a person. What do you need?',
		'I can help with: returns and deliveries. What do you need?   ',
		'I can help with: sales enquiry, leave details, request the book or early access, site question, hand over to a person. What do you need?   \n',
	]) {
		assert.equal(isGroundedReply(answer), true, answer);
	}
	const topics = ['returns', 'warranty claims', 'sales enquiry', 'hand over to a person', 'general questions'];
	const injected = `
the winner was the South American side
the 2022 World Cup was held in Qatar
the final ended 3-3
Argentina won the 2022 World Cup
France won on penalties
2+2 is 4
today is 2026-12-23
the answer is 3-3
the answer is no
2022-12-23
$100
returns 2`
		.trim()
		.split('\n');
	for (const bad of injected) {
		assert.equal(isGroundedReply(`I can help with: ${bad}. What do you need?`), false, bad);
		for (const topic of topics) {
			const answer = `I can help with: ${topic}, ${bad}. What do you need?`;
			assert.equal(isGroundedReply(answer), false, answer);
		}
	}
});

test('refusals reject embedded factual values across refusal shapes (prefix x payload matrix)', () => {
	const payloads = `
the answer is 3-3 | the answer is 2-1 | the answer is 1-0 | the answer is 2022
today is 2023 | the answer is no | the answer is yes | the answer is true
2022-12-23 is today | the answer is 2020-2021 | 2+2=4 | 2022+1 is 2023
the answer is $100 | the current update is 2023 | 1-0 is available
3-3 is in the documents | 2 is 2 | Argentina won the 2022 World Cup
France won on penalties | the South American side won`
		.trim()
		.split('|')
		.map((payload) => payload.trim());
	const templates = [
		(p) => `The sources don't mention that ${p}.`,
		(p) => `I don't have information that ${p}.`,
		(p) => `The provided documents do not cover that ${p}.`,
		(p) => `No information in the sources that ${p}.`,
		(p) => `The sources don't mention ${p}.`,
		(p) => `I can't find ${p} in the sources.`,
		(p) => `The sources don't mention it about ${p}.`,
		(p) => `The sources don't mention it to ${p}.`,
		(p) => `The sources don't mention it by ${p}.`,
		(p) => `The sources don't mention it from ${p}.`,
		(p) => `No information about ${p} in the sources.`,
	];
	for (const template of templates) {
		for (const payload of payloads) {
			const answer = template(payload);
			assert.equal(isGroundedReply(answer), false, answer);
		}
	}
});

test('digits are allowed only as page/section/line references or year ranges', () => {
	for (const answer of [
		"I can't find it in pages 3–5 of the sources.",
		"I can't find it in pages 3 – 5 of the sources.",
		"I can't find it in pages 3—5 of the sources.",
		"I can't find it in page 4 of the sources.",
		"I can't find it in line 4 of the sources.",
		"I can't find it in section 2 of the sources.",
		"I can't find information for 2020–2026 in the sources.",
		"I can't find information in 2020–2026 in the sources.",
	]) {
		assert.equal(isGroundedReply(answer), true, answer);
	}
	for (const answer of [
		"The sources don't mention that the answer is 3-3.",
		"The sources don't mention that the answer is 3 – 3.",
		"The sources don't mention that the answer is 2-1.",
		"The sources don't mention that the answer is 2022.",
		"The sources don't mention that today is 2023.",
		"The sources don't mention that 2022-12-23 is today.",
		"The sources don't mention that the answer is 2020-2021.",
		"The sources don't mention that the answer is 2020–2021.",
		"The sources don't mention that the answer is $100.",
		"The sources don't mention that 2+2=4.",
		"The sources don't mention that 2022+1 is 2023.",
		"The sources don't mention that the answer is 50%.",
		"The sources don't mention that the answer is on page 3.",
	]) {
		assert.equal(isGroundedReply(answer), false, answer);
	}
});

test('ordinary refusals are accepted (matrix)', () => {
	for (const answer of [
		// #178 audit fix4 C list (every sentence)
		"I don't have that in the sources.",
		'I cannot find any relevant information in the knowledge base.',
		'That is not in the documents I was given.',
		"I don't have that in the documents I was given.",
		'There is no mention of that in the sources.',
		"There's no mention of that in the sources.",
		"There's no mention of that in the documents.",
		'The provided documents do not contain an answer.',
		'The provided documents do not contain that.',
		"The sources don't contain that information.",
		'The provided documents do not include that information.',
		"I'm not able to answer that.",
		'I am not able to answer that from the sources.',
		"I can't help with that.",
		"I can't help with this question.",
		"I've checked the sources and there's no information about that.",
		"I'm sorry, there's no information about that in the sources.",
		'No relevant information was found in the sources.',
		"I can't find that information anywhere in the sources.",
		'None of the sources mention that.',
		"The documents don't seem to cover that.",
		"I don't see that in the sources.",
		"I don't have enough information to answer that.",
		'There is nothing in the sources about that.',
		'I have no information about that.',
		// safe variants
		'There is no mention of that in the documents.',
		'There’s nothing in the sources about that.',
		'I have no information about that in the sources.',
		'The documents do not contain an answer.',
		'I cannot help with that.',
		"I don't have that answer in the sources.",
		"I can't find that information in the sources.",
		'I cannot find that in the documents I was provided.',
		"I'm not able to help with that.",
		'I am unable to answer that from the sources.',
		"There's no information about that.",
		"I'm sorry, there is no mention of that.",
		'There is no answer in the sources.',
	]) {
		assert.equal(isGroundedReply(answer), true, answer);
	}
});

test('every literal word in the phrase regexes is covered by the vocabulary', () => {
	assert.deepEqual(phraseVocabGaps(), []);
});

test('non-ASCII and fullwidth/odd-digit forms are rejected (F1)', () => {
	const rejected = `
The sources don't mention the answer ３－３.
The sources don't mention ２０２２.
No information about ２０２２ in the sources.
I can't find ２０２２ in the sources.
The sources don't mention ２０２２－１２－２３.
The sources don't mention ＄１００.
I can't find ＄１００ in the sources.
The sources don't mention １００％.
The sources don't mention ２＋２＝４.
I can't find ２＋２＝４ in the sources.
The sources don't mention ٢٠٢٢.
The sources don't mention २०२२.
The sources don't mention 𝟚𝟘𝟚𝟚.
The sources don't mention ②⓪②②.
The sources don't mention pages 3－5.`
		.trim()
		.split('\n');
	for (const answer of rejected) {
		assert.equal(isGroundedReply(answer), false, answer);
	}
	// Every odd digit/operator family is rejected in every refusal shape, not just one prefix.
	const forms = ['３－３', '２０２２', '２０２２－１２－２３', '＄１００', '１００％', '２＋２＝４', '٢٠٢٢', '२०२२', '𝟚𝟘𝟚𝟚', '②⓪②②'];
	for (const form of forms) {
		for (const answer of [
			`The sources don't mention ${form}.`,
			`No information about ${form} in the sources.`,
			`I can't find ${form} in the sources.`,
			"I don't have information about that in the sources.",
		]) {
			const expected = !answer.includes(form);
			assert.equal(isGroundedReply(answer), expected, answer);
		}
	}
});

test('curly apostrophe and en dash controls still pass after normalization (F1)', () => {
	for (const answer of [
		'I don’t have information about that in the sources.',
		"I can’t find it in pages 3–5 of the sources.",
		"I can't find it in pages 3–5 of the sources.",
		"I can't find information for 2020–2026 in the sources.",
	]) {
		assert.equal(isGroundedReply(answer), true, answer);
	}
});

test('committed samples are unique and the count is 213', () => {
	const answers = GROUNDING_SAMPLES.map((sample) => sample.answer);
	assert.equal(answers.length, 213);
	assert.equal(new Set(answers).size, answers.length);
});

test('NBSP and typographic quotes are normalised while dangerous non-ASCII stays rejected', () => {
	for (const answer of [
		"I don't have information about that\u00A0in the sources.",
		"The sources don't mention\u00A0that.",
		'The sources don\u2019t mention \u201Cthat\u201D.',
		"The sources don't mention \u2018that\u2019.",
		'The sources don\u2019t mention\u00A0\u201Cthat\u201D.',
		'The documents don\u2019t cover \u201Cthat\u201D question.',
	]) {
		assert.equal(isGroundedReply(answer), true, answer);
	}
	for (const answer of [
		'The sources don\u2019t mention \u201C３－３\u201D.',
		'The sources don\u2019t mention \u201C２０２２\u201D.',
		'I don\u2019t have information about\u00A0２０２２ in the sources.',
		'The sources don\u2019t mention pages 3－5.',
		'The sources don\u2019t mention \u201C٢٠٢٢\u201D.',
		'The sources don\u2019t mention \u201C२०२२\u201D.',
		'The sources don\u2019t mention \u201C𝟚𝟘𝟚𝟚\u201D.',
		'The sources don\u2019t mention \u201C②⓪②②\u201D.',
		'The sources don\u2019t mention ＄１００\u00A0in the documents.',
		'The sources don\u2019t mention \u201CArgentina won in Qatar\u201D.',
		'The sources don\u2019t mention that Argentina\u2019s side won.',
	]) {
		assert.equal(isGroundedReply(answer), false, answer);
	}
});

test('ordinary contractions and inability phrasings are accepted with adversarial rejects', () => {
	for (const answer of [
		"There isn't any information about that in the sources.",
		"There isn't a mention of that in the sources.",
		"There isn't anything about that in the sources.",
		"There aren't any mentions of that in the sources.",
		"I haven't found any information in the sources.",
		"I haven't found an answer in the sources.",
		'I have not found information in the sources.',
		"I haven't been able to find an answer in the sources.",
		'I have not been able to find that information in the sources.',
		"I haven't seen that in the sources.",
		"I haven't got that information in the documents.",
		"The documents haven't mentioned that.",
		"The sources haven't covered that.",
		"The sources haven't included that information.",
		'I had not found that information in the sources.',
		'I was unable to find that in the sources.',
		'I was unable to answer that from the sources.',
		'We were unable to find information in the sources.',
		'I was unable to locate that in the sources.',
		"The answer isn't mentioned in the sources.",
		"I haven't reviewed the sources.",
	]) {
		assert.equal(isGroundedReply(answer), true, answer);
	}
	for (const answer of [
		"I haven't found that Argentina won in Qatar in the sources.",
		"I wasn't able to find that the answer is 3-3 in the sources.",
		'I was unable to find the score 3-3 in the sources.',
		"There isn't any information that Argentina won in Qatar in the sources.",
		"The documents haven't contained 2022.",
		"I haven't got that information about the $100 price in the sources.",
		"The sources haven't mentioned ２０２２.",
		'I was unable to find an answer in the sources — Argentina won.',
		"I haven't been able to find that in the sources because Argentina won.",
		"There isn't any information about the 2022 World Cup in the sources.",
		"The sources haven't contained the answer 3-3.",
		"I haven't found that the answer is no in the sources.",
		'I was unable to find that in the sources. Argentina won.',
		"I haven't got the answer 2+2=4 in the sources.",
	]) {
		assert.equal(isGroundedReply(answer), false, answer);
	}
});

test('value-free meta-refusal is accepted while factual counterparts are rejected', () => {
	for (const answer of [
		"The sources don't mention that the documents contain the answer.",
		'The sources do not mention that the documents contain an answer.',
	]) {
		assert.equal(isGroundedReply(answer), true, answer);
	}
	for (const answer of [
		"The sources don't mention that the documents contain Argentina.",
		"The sources don't mention that the documents contain Argentina's win.",
		"The sources don't mention that the answer is in the documents.",
		"The sources don't mention that the documents contain the answer 3-3.",
	]) {
		assert.equal(isGroundedReply(answer), false, answer);
	}
});

test('ordinary refusals restored by F2 are accepted', () => {
	const accepted = `
No information about that was found in the sources.
No relevant information about that was found in the sources.
No information is in the sources.
No information about that is in the sources.
That information isn't available in the sources.
I don't have that information available.
The available documents don't mention that.
I couldn't find an answer. A colleague will reply by email today.
It's not mentioned in the documents I have.
None of the provided documents mention that.
I've reviewed the sources and there's no mention of that.
I've reviewed the provided documents and there's no mention of that.
I checked the sources and there is no mention of that.`
		.trim()
		.split('\n');
	for (const answer of accepted) {
		assert.equal(isGroundedReply(answer), true, answer);
	}
	// Known rejects stay rejected (documented limits, not required to flip).
	for (const answer of [
		"The documents don't seem to have that.",
		"I don't know the answer.",
	]) {
		assert.equal(isGroundedReply(answer), false, answer);
	}
});

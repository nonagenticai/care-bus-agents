// Run with: node --test proof/grounding.test.mjs
import assert from 'node:assert/strict';
import test from 'node:test';

import {
	GROUNDING_SAMPLES,
	groundingSelfTestFailures,
	isGroundedReply,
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

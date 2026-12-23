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

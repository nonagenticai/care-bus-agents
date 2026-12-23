// Run with: node --test proof/grounding.test.mjs
import assert from 'node:assert/strict';
import test from 'node:test';

import { GROUNDING_SAMPLES, isGroundedReply, runGroundingSelfTest } from './grounding.mjs';

test('every committed grounding sample has the expected verdict', () => {
	const failures = [];
	for (const sample of GROUNDING_SAMPLES) {
		const got = isGroundedReply(sample.answer);
		if (got !== sample.grounded) {
			failures.push(
				`${sample.grounded ? 'ACCEPT' : 'REJECT'} expected (${sample.why}), got ${got ? 'ACCEPT' : 'REJECT'}: ${JSON.stringify(sample.answer)}`,
			);
		}
	}
	assert.deepEqual(failures, []);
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

# Delivery item: carebus-faq-citations
#
# As a website visitor asking a product question,
# I want each cited marker in the FAQ answer resolved to its source URL by prompt number,
# so that I can check the source and never read a bare marker or a citation list on an
# ungrounded reply.
#
# Surface: crates/carebus/src/interaction.rs compose_reply -> the interaction's faq reply ->
# the conversation chat event. The four scenarios are pinned by the flow tests in
# crates/carebus/tests/it/flow.rs; crates/carebus/tests/proof_contract.rs checks the tags and
# the Verify path.

Feature: FAQ answers cite their sources correctly

  @verify=carebus-faq-cite-1
  Scenario: A cited marker resolves to one source URL
    Given the faq_ask tool returns "Conveyor is a game of life [1]."
    And source number 1 has the URL https://nonagentic.ai/blog/conveyor-as-a-game-of-life
    When the interaction composes the visitor's reply
    Then the reply contains the source URL
    And the reply contains no bare [1] marker
    And the reply keeps the answer sentence
    # Verify: crates/carebus/tests/it/flow.rs (faq_reply_carries_one_resolving_citation)

  @verify=carebus-faq-cite-2
  Scenario: Markers map by prompt number, not source position
    Given five out-of-order sources numbered 5, 3, 1, 4, 2
    When the answer cites [1] and [5]
    Then [1] resolves to source 1's URL
    And [5] resolves to source 5's URL
    # Verify: crates/carebus/tests/it/flow.rs (faq_reply_maps_markers_by_number)

  @verify=carebus-faq-cite-3
  Scenario: An ungrounded answer is the fallback with no citation list
    Given the faq_ask tool returns no citations
    When the interaction composes the visitor's reply
    Then the reply is the configured FAQ fallback
    And the reply contains no URL
    # Verify: crates/carebus/tests/it/flow.rs (faq_fallback_has_no_citations)

  @verify=carebus-faq-cite-4
  Scenario: The stored resolution keeps the original answer and source ids
    Given the faq_ask tool returns a cited answer and its sources
    When the interaction composes the visitor's reply
    Then the rendered reply resolves the citation
    And the stored resolution keeps the original answer text with its marker
    And the stored resolution keeps the citation ids and sources
    # Verify: crates/carebus/tests/it/flow.rs (stored_answer_keeps_markers)

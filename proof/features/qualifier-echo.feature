# Delivery item: the qualifier recovers the field the agent asked for.
#
# Live evidence 2026-12-05 (website_chat, Poppy ebook flow): the platform qualifier
# returned `{"title":"Extraction","fields":"{\"email\":\"…\",\"language\":\"nl\"}"}`
# instead of the flat slot map, so `language` was never filled and the agent asked
# the same question again. The nested wrapper and a missing extraction are both
# recovered deterministically; a real extracted value always wins.

Feature: A direct answer fills the field the agent asked for

  @verify=carebus-qualifier-unwrapped-fields
  Scenario: a nested wrapper is unwrapped
    Given a model extraction shaped {"title":"Extraction","fields":"{\"language\":\"nl\"}"}
    When the interaction reads the extraction
    Then the language slot is "nl"
    And the wrapper keys are not slots
    # Verify: crates/carebus/src/interaction.rs (test a_wrapped_extraction_is_unwrapped_and_the_wrapper_is_removed)

  @verify=carebus-qualifier-echoed-answer
  Scenario: the answer to the question fills the field
    Given the agent just asked for the language
    When the visitor answers "Nederlands edition (nl)"
    Then the language slot is "nl", not the whole sentence
    And an extracted value is never overwritten
    And a question back does not fill the field
    And with no question outstanding nothing is invented
    # Verify: crates/carebus/src/interaction.rs (test the_answer_to_the_asked_question_fills_the_field)

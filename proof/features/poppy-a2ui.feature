# Delivery item: poppy-a2ui-agent-surfaces
#
# As a visitor who reached the website chat through a personal agent,
# I want the agent's questions to arrive as an interactive A2UI card that keeps
# current as I answer, so that I can choose an edition and give my email without
# leaving the conversation.
#
# Surface: carebus-api webchat channel -> the interaction's Ask turn -> the
# ChatEvent's `ui` field (A2UI 1.0). Transport (Poppy) and rendering (the MCP
# App connector) are the other halves of the unit.

Feature: The agent's questions carry live A2UI surfaces

  @verify=poppy-a2ui-agent-ask-surface
  Scenario: the missing-field question carries an A2UI surface
    Given a website visitor messages the chat about the Common Practice ebook
    When the agent asks which edition
    Then the agent event carries a v1.0 createSurface for the Basic Catalog
    And the surface has an edition Button per language with a select_edition action
    And a gated, unclear or published turn carries no ui
    # Verify: crates/carebus/src/a2ui.rs (tests; the webchat events route carries `ui`)

  @verify=poppy-a2ui-agent-updates
  Scenario: the surface updates as the conversation advances
    Given the picker surface was sent
    When the visitor answers "Nederlands edition (nl)"
    Then the next agent event carries updateComponents for the same surfaceId
    And it shows a TextField bound to /email and a send_ebook button
    And the final ebook resolution carries a result card
    # Verify: crates/carebus/src/a2ui.rs (tests); crates/carebus/src/interaction.rs (tests)

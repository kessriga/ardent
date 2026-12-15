## ADDED Requirements

### Requirement: Declare and resolve semantic Move

A plugin’s semantic Move command SHALL inherit `>lsp.move` with a required destination node path. Ardent SHALL expose
the stable command ID and argument offline, check the plugin action grant and required server capabilities separately,
and resolve the selected declaration, its uses and dependencies against the reviewed workspace. Language rules SHALL
come from the provider.

#### Scenario: Inspect Rust Move offline

- **WHEN** a reader inspects `>rust.move` in Commands with the Rust server disabled
- **THEN** the reader sees `>lsp.move` and the required `destination` argument
- **AND** semantic Move is unavailable with a reason, while an eligible sibling reorder still works

#### Scenario: Distinguish a server suggestion from permission

- **WHEN** a server advertises a refactoring named Move but the selected node lacks the plugin’s workspace action grant
- **THEN** inspection executes no server command and a direct request cannot prepare the move

#### Scenario: Fail to establish the required bindings

- **WHEN** a server supports Rename but lacks information required to verify Move or stops during preparation
- **THEN** the caller sees why Move cannot proceed and no structural fallback writes the source

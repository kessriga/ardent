# Spec Delta

## MODIFIED Requirements

### Requirement: Preview an action and resolve outstanding properties

Given an action, target, revision and declared arguments, preview SHALL return outstanding properties or a complete,
verified candidate. Callers SHALL be able to supply a subset and preview again. Preview and cancellation SHALL preserve
source, structure, views and configuration. Execution SHALL recheck revision, grants, restrictions and candidate
validity before publishing a complete request.

#### Scenario: Describe an outstanding property to a caller

- **WHEN** preview needs a value for a prospective node
- **THEN** the entry identifies its draft owner, qualified property, value type, display order, description and any
  constraints or allowed values
- **AND** a valid suggested default appears separately from supplied initialization values

#### Scenario: Fill in two names during union creation

- **WHEN** preview receives the union's name and its required first field still lacks a name and a type
- **THEN** it requests only the first field's `system.root.name` and `rust.field.declared-type`
- **WHEN** the caller supplies both for that owner
- **THEN** preview returns the verified candidate with the union's original name and writes nothing

#### Scenario: Reject a mismatched initialization value

- **WHEN** a submitted value refers to a different preview, owner or declaration, violates its type or allowed values,
  or the source revision has changed
- **THEN** the host rejects the request and leaves the project untouched

#### Scenario: Preview an action that needs no initialization

- **WHEN** a caller previews an enabled property edit with a valid selector and value at the current revision
- **THEN** the same interface returns a verified candidate ready for approval without requesting more values

## ADDED Requirements

### Requirement: Resolve outstanding creation values by owner and property

Terminal, CLI and hosted agent previews SHALL request each missing required input once per draft owner and qualified
declaration, including required descendants. Valid existing or calculated values SHALL satisfy the requirement. Preview
SHALL offer only valid defaults and require an explicit answer. Execution SHALL reject a stale scope or incomplete
candidate. Creation SHALL keep its existing action arguments.

#### Scenario: Confirm a suggested priority

- **GIVEN** two tags require `review.priority` on a new field and the property defaults to 5
- **WHEN** a caller supplies the field's name and type
- **THEN** preview still requests one priority and offers 5
- **WHEN** the caller accepts 5 and approves the completed draft
- **THEN** the new node owns 5 through sync and reopen

#### Scenario: The same declaration belongs to two children

- **WHEN** two new children need the same qualified property and only the first has received an answer
- **THEN** preview requests the property only on the second child
- **AND** an absent date or an intrinsic zero outside the permitted range supplies no suggestion

#### Scenario: Complete a calculation from its inputs

- **WHEN** a required due date follows from a required start date that the caller supplies
- **THEN** preview recalculates the date and requests no separate due date
- **AND** if the calculation fails, preview identifies the calculation and cannot approve an incomplete candidate

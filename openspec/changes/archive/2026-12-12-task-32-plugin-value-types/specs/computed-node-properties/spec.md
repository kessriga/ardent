# Typed values in formulas

## MODIFIED Requirements

### Requirement: Evaluate properties for the configured node

Ardent SHALL evaluate inherited formulas independently. Each formula receives `node` and its `descendants` in document
order. Each input node exposes its kind, ordinary label, named source properties and resolved stored entries grouped by
enabled view plugin. A successful formula SHALL supply text, an integer, a finite floating-point number, a boolean, a
Range or a value of an enabled plugin type as the declared property value.

#### Scenario: Count checkbox items in a section

- **WHEN** a heading with a section-counting tag contains two checked items, one unchecked item and a plain item, and
  its subheading contains one checked and one unchecked item
- **THEN** a count on the heading filtered by `in_section` shows 2/3, with the Markdown format plugin alone
- **AND** the subheading contributes to a formula using all `descendants`, which can count 3/5 across both sections

#### Scenario: Find deadlines from a particular view

- **WHEN** one unfinished item has two resolved markdown-task entries with a deadline and another has a deadline only
  from a different view plugin
- **THEN** a formula counting items with any markdown-task deadline counts one item
- **AND** orphaned entries contribute to neither item

## ADDED Requirements

### Requirement: Read a plugin value by its declaration

CEL SHALL expose a populated plugin property under its qualified declaration key in `properties` on the receiving node,
its children and descendants. Unset values SHALL have no key. A typed read of invalid text or multiple supplying entries
SHALL identify the property and cause. The `views` map SHALL retain the original stored fields for each resolved entry.

#### Scenario: An older deadline is still present

- **WHEN** a checkbox stores `next Friday` and a formula reads it as `datetime.DateTime`
- **THEN** the formula reports the invalid `markdown.task.deadline` and publishes no result
- **AND** `node.views["markdown-task"][0].deadline` still yields `next Friday` and a presence count still includes it

#### Scenario: Two entries supply a deadline

- **WHEN** two entries on the same checkbox supply `markdown.task.deadline`
- **THEN** a typed read reports the ambiguous property and the reader can still inspect both entries in `node.views`

### Requirement: Compose plugin operations within the formula budget

CEL SHALL pass a typed property or operation result to a matching enabled operation and expose the returned value and
its fields to the rest of the formula. Calls SHALL count against the existing execution limits and SHALL preserve
source, configuration and stored view data. A failed operation SHALL invalidate only results that depend on it.

#### Scenario: Calculate a leap day and step back

- **GIVEN** a checkbox has one stored deadline of `2028-02-28`
- **WHEN** a formula evaluates `nextDate(node.properties["markdown.task.deadline"]).date`
- **THEN** the displayed result is `2028-02-29`
- **AND** `previousDate(nextDate(node.properties["markdown.task.deadline"]))` yields a DateTime dated `2028-02-28` with
  time unset
- **AND** the source and view entry retain their original bytes after evaluation and reopening

#### Scenario: Refresh a formula after a deadline edit

- **WHEN** the reader changes only the deadline to `2028-02-29`
- **THEN** the next date formula displays `2028-03-01` on refresh

#### Scenario: Reject a string or an excessive calculation

- **WHEN** a formula calls `nextDate("2028-02-28")` or exhausts its budget through repeated plugin calls
- **THEN** the inspector identifies the failed formula and the type error or execution limit
- **AND** an independent checkbox count still displays its result

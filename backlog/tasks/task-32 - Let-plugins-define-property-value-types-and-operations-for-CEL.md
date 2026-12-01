---
id: TASK-32
title: Let plugins define property value types and operations for CEL
status: To Do
assignee: []
created_date: '2026-11-30 23:27'
updated_date: '2026-11-30 23:28'
labels: []
dependencies:
  - TASK-28
references:
  - TASK-26
  - TASK-33
type: feature
ordinal: 32000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
A property declaration needs a value type, such as String or Boolean. A node’s immutable `type` identifies its format
tag. A plugin should also be able to supply a value type and operations on its values. For example, a `datetime` plugin
could supply `DateTime` and operations to obtain the next and previous date.

Use the date example to settle the operation signatures, the meaning of stepping a date, and how a value is stored and
validated. Formulas written in Common Expression Language (CEL) should be able to use these operations before the
context menu exists. The command interface should later expose the same operations on a selected property.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 A property can declare a built-in value type or the DateTime type supplied by the datetime plugin.
- [ ] #2 A DateTime value survives saving and reopening. An invalid value produces a diagnostic.
- [ ] #3 CEL can call both plugin operations on a DateTime property and use the returned values in a formula.
- [ ] #4 Evaluating a date formula leaves the stored input unchanged.
<!-- AC:END -->

## Definition of Done
<!-- DOD:BEGIN -->
- [ ] #1 Changed Markdown is formatted with rumdl
- [ ] #2 README and specs match the new behavior
- [ ] #3 OpenSpec change archived in the same PR when the task has one
- [ ] #4 For code or input changes, record the maintainer’s passing just check after the last fix.
- [ ] #5 For prose or planning changes alone, the documentation checks pass.
<!-- DOD:END -->

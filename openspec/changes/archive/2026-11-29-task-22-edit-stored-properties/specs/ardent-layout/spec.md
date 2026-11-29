# Spec Delta

## ADDED Requirements

### Requirement: Declare writable stored fields in a view manifest

A stored view plugin MAY declare writable fields in an optional `writable_fields` mapping in `plugin.yaml`. Each key
SHALL name a stored field and its value SHALL identify the field’s edit type. Ardent SHALL support `date` for a calendar
date stored as text. Omitting the mapping SHALL preserve compatibility with existing view packages and leave their
contributions read-only.

#### Scenario: The Markdown task package declares its deadline

- **WHEN** an enabled Markdown task package declares `writable_fields: {deadline: date}` and associates an existing
  inline row with that field
- **THEN** the reader can edit that row as a date

#### Scenario: Install a package with the existing manifest format

- **WHEN** a view plugin supplies inline rows and its manifest omits `writable_fields`
- **THEN** the reader can display its rows and they remain read-only

#### Scenario: Unsupported edit type

- **WHEN** a view manifest declares an unrecognized edit type
- **THEN** Ardent reports the invalid declaration and preserves the plugin’s stored view files

## ADDED Requirements

### Requirement: Hold the creation confirmation

After successful creation and sync the browser SHALL show the created node path in the bottom message bar. It SHALL read
`browser.message_hold_ms` from the personal configuration as a nonnegative integer number of milliseconds, with a
default of 1000. A value of zero SHALL suppress the confirmation. The browser SHALL remain responsive during the hold
and clear the confirmation at expiry even without further input. Errors and active operations SHALL take precedence.

#### Scenario: Refresh while the confirmation is visible

- **WHEN** a file refresh arrives during the one-second default hold
- **THEN** the confirmation remains visible until the hold ends or another action supersedes it

#### Scenario: Configure the duration

- **WHEN** the reader sets `browser.message_hold_ms` to 2000 and creates a child
- **THEN** the idle browser displays the confirmation for two seconds

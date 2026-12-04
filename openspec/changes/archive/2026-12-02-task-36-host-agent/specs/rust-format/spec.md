# Rust format

## ADDED Requirements

### Requirement: Set function visibility and return type

The Rust format plugin SHALL grant `set visibility` by default on `rust.fn` and `set declared-type` by default on
`rust.return`. A caller SHALL be able to insert a missing modifier or return annotation and replace a written value.
Each input SHALL describe one property value. Ardent SHALL preserve the body and all source outside the requested
property edit. A successful edit SHALL require neither a compiling function nor an inferred return expression.

#### Scenario: Write and replace visibility

- **WHEN** a caller sets `visibility` to `pub` on a private function, then sets it to `pub(crate)` using the refreshed
  revision
- **THEN** the function has exactly one visibility modifier, `pub(crate)`, and its attributes, parameters and body keep
  their bytes

#### Scenario: Write and replace the return type

- **WHEN** a caller sets `declared-type` to `u32` on the return child of `fn reset() {}`
- **THEN** the result is `fn reset() -> u32 {}` and sync reports `declared-type: u32` at the original return path
- **AND** setting it to `Result<u32, E>` on the refreshed revision replaces only the type and leaves the body empty

#### Scenario: Return before a where clause

- **WHEN** a caller sets a return type on an eligible function with a written where clause
- **THEN** the annotation appears between the parameter list and the where clause and the existing clause keeps its
  bytes

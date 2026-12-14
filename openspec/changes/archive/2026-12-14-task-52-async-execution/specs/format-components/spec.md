# Spec Delta

## ADDED Requirements

### Requirement: Isolate cancellation of a format scan

The host SHALL be able to interrupt a cancellable scan in progress. It SHALL preserve the last good structure and stamp
for that file, discard the interrupted instance and give the next call a fresh instance and budget. A cancellation SHALL
affect only the targeted request. The host SHALL distinguish it from a syntax error or exhausted execution budget.

#### Scenario: Interrupt a scan before it returns

- **GIVEN** a tracked file has a previous structure and its format plugin is still scanning the new revision
- **WHEN** the host cancels that scan before the plugin returns
- **THEN** the host reports cancellation to the caller and leaves the previous structure and stamp unchanged
- **AND** a later sync can scan the new revision and produce the same outline as a fresh run

#### Scenario: Cancel a request queued for a shared format

- **GIVEN** sync is scanning `one.rs` and a preview for `two.rs` waits to use the Rust format plugin
- **WHEN** the reader cancels the preview
- **THEN** sync can finish scanning `one.rs` with its original budget
- **AND** cancellation cannot interrupt a later request that uses the same plugin

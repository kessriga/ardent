## MODIFIED Requirements

### Requirement: Format-owned child declarations and permissions

A format plugin MAY publish required child names, their types and separate permissions for project extensions. The host
SHALL check each declared slot against the scan before applying project contributions. A typed slot SHALL name a known
type and accept that type or a refinement. A plugin without layout declarations SHALL keep its scan behavior and grant
no extensions to its own definitions.

#### Scenario: Validate the Rust function layout

- **WHEN** the Rust component omits one of the four named direct children it declares for a function
- **THEN** the host reports the invalid scan and sync retains the last valid structure for the file

#### Scenario: Resolve a function child before scanning source

- **WHEN** the Rust component describes the `generic-params` child of `rust.fn`
- **THEN** the host can resolve its type as `rust.generic-params` from the plugin declarations alone

#### Scenario: Open a component with no child declarations

- **WHEN** a scanner supplies kinds without declaring a child layout
- **THEN** its scan can return ordinary nested nodes as before, and a project tag can still add a child to one of them

#### Scenario: Preserve source values after grouping

- **WHEN** a reader inspects two parameters with different written types across two functions
- **THEN** each parameter shows the type for its own source declaration after the function children are grouped

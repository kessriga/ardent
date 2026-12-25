# format-components Specification

## Purpose

Defines how an installed format plugin describes itself, scans source bytes and returns nodes that Ardent can use to
build an outline.

## Requirements

### Requirement: Versioned scanner interface

A format component SHALL export `ardent:format/scanner@0.1.0` from the `format-plugin` world. Its `describe` function
SHALL return its name, version, default file patterns and search prefixes. A missing or incompatible export SHALL fail
package verification.

#### Scenario: Unsupported interface

- **WHEN** a configured Rust package exports only an unsupported scanner version and the Markdown package is valid
- **THEN** sync names the Rust plugin in its error, retains existing structures, scans changed Markdown files and exits
  with status 1

### Requirement: Deterministic scan results

The scanner SHALL accept source bytes and return either nodes in document order, the first syntax error with a one-based
line and character column, or a failure message. Given the same component and bytes, the result SHALL be the same across
supported platforms and regardless of earlier scans.

#### Scenario: Reuse after a syntax error

- **WHEN** the Rust component scans a valid fixture, an incomplete Rust file, and the same valid fixture again
- **THEN** both successful calls return identical nodes, labels, parents and byte ranges

### Requirement: Validation before outline construction

The host SHALL verify document order, parent indices, tree nesting, parent containment and source bounds before building
the outline. Each label range SHALL fit within its node. A malformed result SHALL fail the file's scan.

#### Scenario: Invalid child range

- **WHEN** a format plugin returns a child whose range extends beyond its parent
- **THEN** sync reports the affected file, preserves its previous structure and stamp if present, continues with other
  files, and exits with status 1

### Requirement: Bounded and isolated execution

The host SHALL limit guest memory and execution, supply deterministic clocks and randomness, and deny ambient
filesystem, network and environment access. Each active format SHALL run in its own instance. After a trap or exhausted
budget, the next scan of that format SHALL start in a fresh instance with a fresh budget.

#### Scenario: Execution budget exhausted

- **WHEN** a component exceeds its budget on one file and can scan the following file within budget
- **THEN** sync reports the first file and leaves its last good structure intact, writes the following file's structure,
  and exits with status 1

#### Scenario: Cold and warm query scans

- **WHEN** a component exports `ardent:format/query-preparation@0.1.0`
- **THEN** the host SHALL call `prepare` once before the first scan in each instance, with a separate execution budget
- **AND** the first file SHALL receive the same scan budget as each subsequent file

### Requirement: Optional source highlighting

A format plugin MAY export a highlighter alongside the required scanner. The highlighter SHALL identify syntax
categories using ordered, disjoint, nonempty half-open byte ranges in the supplied source. The host SHALL bound the call
and validate the result before using any ranges.

#### Scenario: A scanner-only plugin

- **WHEN** a reader opens a file whose installed format plugin supplies only the scanner
- **THEN** the reader sees the plain source and can select nodes in its outline

#### Scenario: An unusable highlight result

- **WHEN** an otherwise valid scanner returns overlapping or out-of-bounds highlight ranges, or its highlight call traps
- **THEN** the reader sees plain source and can navigate the outline
- **AND** the file keeps its successful scan result

### Requirement: Plugin-owned inline properties

A format plugin MAY supply ordered, named property values for nodes in its outline. The host SHALL show a property
inline only when the plugin explicitly opts that property in. It SHALL associate each value with its node in the
matching source revision. A plugin that exports only the supported scanner SHALL remain usable.

#### Scenario: A plugin supplies two properties

- **WHEN** a plugin supplies two named values for a node and opts only the second into inline display
- **THEN** opening that node’s properties shows only the second value, with its supplied name

#### Scenario: A scanner-only plugin

- **WHEN** the reader opens a file with an installed scanner-only plugin
- **THEN** its outline and preview remain available and Tab adds no property rows

#### Scenario: Unusable properties

- **WHEN** a property call fails or returns a value for a node outside the matching outline
- **THEN** the browser discards the property result for the file and keeps its outline and preview available

### Requirement: Type tags for every scanned format

The host SHALL accept type declarations and source values from the same scan revision. A plugin MAY refine a node’s type
independently of its kind. The host SHALL qualify each plugin tag with its tag namespace. For scanners without
declarations it SHALL use `<namespace>.<kind>`. The file root SHALL use `<namespace>.file`. Type alone SHALL add no
inline row.

#### Scenario: Read a mixin alongside a structural type

- **WHEN** a component declares `vis-item` with `[#system.tag]` and `fn` with `[#system.node, vis-item]`
- **THEN** the host resolves their types as `#system.tag` and `#system.node` and lists only `vis-item` as an additional
  tag on `fn`
- **AND** the host uses `#system.node` for the file type and for declarations that omit a marker

#### Scenario: A format uses a separate tag namespace

- **WHEN** a format plugin named `company-parser` uses the namespace `demo` and declares a structural type `section` and
  a mixin `captioned`
- **THEN** the browser identifies the file as `demo.file`, the section as `demo.section` and the mixin as
  `demo.captioned`
- **AND** the project still enables the format plugin by its package name `company-parser`

#### Scenario: An existing scanner supplies only kinds

- **WHEN** a scanner named `demo` reports a child with kind `section`
- **THEN** the browser can inspect types `demo.file` and `demo.section`, navigate the original paths and preview the
  source

#### Scenario: A format refines a structural kind

- **WHEN** a format plugin identifies a checkbox among ordinary list items
- **THEN** the properties identify the checkbox type while its structural kind and sibling numbering remain those of an
  item

### Requirement: Optional descriptions for format declarations

A format plugin MAY describe its type tags and their property declarations. Ardent SHALL expose supplied property
descriptions to the reader. A component that omits documentation SHALL continue to open with its existing declarations
and values.

#### Scenario: Inspect a documented checkbox state

- **WHEN** a reader inspects the bundled Markdown checkbox's checked property
- **THEN** they can read its Boolean value type, its visibility and the plugin's explanation of the checkbox state

### Requirement: Format-owned child declarations and permissions

A format plugin MAY publish required child names, their types and whether projects can extend the tag. The version 0.1
layout permits extension only when both of its permission bits are true. The host SHALL check each declared slot against
the scan before applying project contributions. A typed slot SHALL name a known type and accept that type or a
refinement. A plugin without layout declarations SHALL keep its scan behavior and grant no extensions to its own
definitions.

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

### Requirement: Describe empty syntax for a format type

A format plugin MAY declare a visibility default and an empty spelling for a node type. The host SHALL use these
declarations and the node's source range to distinguish an empty part from written content. A format without these
declarations SHALL retain the ordinary visibility default.

#### Scenario: Identical source text in two different types

- **WHEN** the Rust component reports `()` for an empty parameter list and a written unit return
- **THEN** the empty spelling hides the parameter list and the function shows the written `return-type: ()`

### Requirement: Optional support for source creation

A format plugin MAY declare create grants on its tags, supported child types for a parent and owners of named inputs.
The plugin SHALL receive the source snapshot, parent identity, child type and only its format inputs in signature order.
It SHALL validate those inputs and return one byte offset and the bytes to insert or a diagnostic. The host alone SHALL
write source. It SHALL preserve each binding and distinguish omitted inputs from empty strings.

#### Scenario: Omit an input before another supplied value

- **GIVEN** a format exports `creation-slots` and declares a name, an optional Boolean, an optional note and a rank
- **WHEN** a caller supplies `--name x --note= --rank 4`
- **THEN** the plugin receives `some("x")`, `none`, `some("")` and `some("4")` in order
- **AND** the host validates only the supplied values

#### Scenario: Preserve the earlier ordered interface

- **GIVEN** a format exports only the original ordered creation interface
- **WHEN** a caller omits trailing optional inputs
- **THEN** the plugin receives the supplied prefix in signature order
- **WHEN** a caller skips an input before a later supplied value
- **THEN** Ardent explains the limitation and leaves the source unchanged

#### Scenario: Forward arguments without interactive input

- **WHEN** a caller requests `create-node rust.fn --name reset` on an eligible Rust node
- **THEN** the Rust plugin receives `rust.fn` and the function's name `reset` and can prepare an insertion using only
  those inputs, the parent and the source bytes

#### Scenario: A scanner predates source actions

- **WHEN** an installed format plugin omits creation support
- **THEN** its files still scan and open normally and discovery offers no create operation for them

#### Scenario: A plugin fails while preparing an edit

- **WHEN** the plugin rejects the supplied values, traps or returns an invalid offset
- **THEN** the caller receives a failure and the original source stays intact

### Requirement: Reuse prepared formats within a project session

The browser SHALL reuse each verified format instance for previews, source actions and sync while its package and
compilation cache scope remain current. A noninteractive create command SHALL reuse the same instance for insertion and
its subsequent sync. Ardent SHALL still check the package, source revision and action permissions for each submission.

#### Scenario: An installed package changes during a draft

- **WHEN** a reader submits a draft after replacing the format component with a same-version build that removes the
  create grant
- **THEN** Ardent rejects the request using the new package and preserves the source

### Requirement: Discover editable source properties for the property viewer

A format plugin MAY report supported property declaration keys grouped by scan node for a file revision. The host SHALL
validate the result and intersect it with effective grants. A format without the batch export SHALL use its existing
edit discovery interface. Saving SHALL recheck the concrete target, grant and source revision.

#### Scenario: Discover editable Rust function properties

- **WHEN** a file contains a free function and a trait method
- **THEN** return type is editable on both and visibility is editable on the free function

### Requirement: Describe and prepare source property edits

A format plugin MAY grant set on named properties, describe argument types and constraints, and prepare one bounded
replacement. Ardent SHALL verify the target and requested value before publishing the edit. Components without this
optional interface SHALL retain their existing scan and create behavior.

#### Scenario: Write outside the selected property

- **WHEN** a plugin proposes an out-of-bounds replacement, changes a sibling, or returns bytes that do not produce the
  requested property at the target
- **THEN** Ardent rejects the edit and preserves the file

#### Scenario: Installed component supports only creation

- **WHEN** the installed component implements the existing create interface and omits the property-edit interface
- **THEN** its prior create requests still work and the outline and agent discover no set action for that component

### Requirement: Describe an atomic subtree removal

A format plugin MAY expose deletion support. For each eligible concrete node in a source revision, it SHALL identify the
complete source extent to remove, including attached syntax and required boundary separators. A plugin that cannot
identify such an extent SHALL omit the offer. The host SHALL accept only a removal confined to the selected tracked
file.

#### Scenario: Load an existing component

- **WHEN** a project uses a scanner component without deletion support
- **THEN** it continues to produce its outline and discovery offers no delete action for its nodes

#### Scenario: Reject an invalid extent

- **WHEN** a component reports an empty or out-of-bounds extent for a written node, or one that consumes an unrelated
  sibling
- **THEN** Ardent rejects the deletion and the source bytes stay intact

### Requirement: Describe the prospective structure of a creation choice

For each supported parent, child type and revision, the format SHALL identify the proposed node and any required
descendants, their applicable declarations, source constraints and values it can supply. The host SHALL resolve missing
values against qualified properties on their draft owners. It SHALL reject ambiguous or malformed descriptions before
offering an executable creation. A creation signature MAY bind a String input to the inherited `system.node.content`
property.

#### Scenario: Resolve a source content input

- **WHEN** a bundled format offers an input for written text previously exposed as a local `text` property
- **THEN** the input is named `content` and binds to `system.node.content` on its draft owner
- **AND** an earlier component with a declared format-local `text` binding keeps its own input name and declaration

#### Scenario: Create the same field tag in two source forms

- **WHEN** the selected child type is `rust.field` on a braced struct or a tuple struct
- **THEN** both prospective fields require a declared type, and only the braced field needs a written name
- **AND** the component preparing the insertion receives the values resolved for the selected source form

#### Scenario: Load a component with the earlier creation interface

- **WHEN** a component uses the earlier ordered creation interface for an offer with known property bindings
- **THEN** the host preserves its supported inputs, order and constraints through an adapter and exposes the properties
  to both callers through preview
- **AND** an ambiguous or unmapped input makes that offer unavailable with a reason

### Requirement: Describe legal sibling placements and their source extents

A format plugin MAY offer sibling placement. For each supported placement it SHALL identify the complete source subtree,
the destination boundary and any required separator changes. The host SHALL accept only a bounded edit that preserves
unrelated bytes and rescans to exactly the requested sibling order with the same nodes, parents and descendants.

#### Scenario: An installed scanner has no move support

- **WHEN** a caller browses nodes produced by a format plugin without sibling placement support
- **THEN** scanning still works, discovery offers no enabled move, and a direct request leaves source intact

#### Scenario: A candidate produces the right order by rewriting another item

- **WHEN** a plugin proposes a move that also rewrites a neighboring item's contents, supplies an out-of-range extent,
  or makes an existing descendant change parents
- **THEN** Ardent rejects the candidate before publishing any source or view edits

#### Scenario: Discovery in a long list of interchangeable siblings

- **WHEN** a format plugin certifies that every placement within a group of siblings preserves the outline
- **THEN** discovery lists the eligible positions from that single result, and executing a move still verifies the
  chosen permutation against the current source

### Requirement: Supply tag expressions on a format type

A format package SHALL be able to attach prototype tags and computed property declarations to its component's local
types through its manifest. The host SHALL resolve local type names in the format namespace and apply the declarations
in project and single-file browsing.

#### Scenario: Load the bundled Markdown list declaration

- **WHEN** Ardent loads the Markdown package
- **THEN** the list type includes `utils.check-counter` and supplies the conditional template for `system.node.label`
- **AND** a package that names an unknown local type in its manifest tag settings receives a declaration error

### Requirement: Call format functions from CEL

A format plugin MAY expose named functions over nodes through its component. The host SHALL bind each function under the
package name for the current document. A function SHALL declare its scalar result type. Invalid responses and calls
outside a function's domain SHALL produce diagnostics for the affected formulas.

#### Scenario: Use a plugin function inside a project formula

- **WHEN** a project formula visits Markdown heading descendants and calls `markdown.headingLevel(n)` on each
- **THEN** each call uses the selected descendant and the current Markdown source
- **AND** a component without function exports continues to supply its existing outline and properties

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

### Requirement: Offer structural and semantic relocation independently

A format plugin SHALL be able to offer structural moves, semantic moves or both for a selection. The plugin SHALL
identify the complete source extent, valid insertion boundary, required separators and any semantic repairs or
conflicts. The host SHALL validate the proposed edits and rescanned outlines before review. The plugin SHALL have no
direct write access.

#### Scenario: Load an older component

- **WHEN** a package supports scanning and sibling placement but supplies no relocation capability
- **THEN** the outline and sibling moves remain available and no change of parent is offered

#### Scenario: Use a second provider with different rules

- **WHEN** a test plugin permits a structural move for one type and requires semantic review for another
- **THEN** both callers see those distinctions through the shared workflow
- **AND** the plugin can reject an inaccessible dependency instead of proposing a visibility change, without any
  Rust-specific input

#### Scenario: Propose an invalid candidate

- **WHEN** a provider omits a descendant, changes an unrelated use, supplies an invalid range or returns a different
  parent
- **THEN** Ardent identifies the invalid candidate and offers no approval
- **AND** an edit that omits a required repair fails even when the remaining replacements are permitted

#### Scenario: Select a bundled verifier

- **WHEN** a Rust package declares `move-engine: rust` on its semantic Move command or omits that key
- **THEN** the host requires the bundled Rust verifier in either case
- **AND** it rejects that verifier on another package or command and accepts no worker path or arguments

### Requirement: Verify substitutions of enclosing parameters

A format plugin MAY propose substitutions of enclosing generic parameters during semantic Move. The host SHALL accept
only the exact uses within the selected subtree and the corresponding destination parameter names that it can
independently verify. It SHALL reject the entire move if the projected bindings differ. Older components SHALL retain
their existing operations.

#### Scenario: Reject a substitution outside the verified set

- **WHEN** a provider changes an unrelated identifier with the same spelling, changes a comment, supplies a different
  destination name or omits a required substitution
- **THEN** the host reports an invalid move before approval and preserves every file

#### Scenario: Load a component without substitution support

- **WHEN** the installed component supports module moves but cannot propose a required change of parameter names
- **THEN** the outline and agent omit destinations that require substitutions and direct requests fail before approval
- **AND** permitted module moves and moves that need no substitutions remain available

### Requirement: Verify related subtrees in one semantic move

A format plugin MAY propose additional subtree moves required by the selected declaration. The host SHALL independently
check the complete set of sources, destinations, insertion boundaries and permitted repairs against the same workspace.
It SHALL limit semantic queries to verified source subtrees and reject any mismatch before approval. A component without
this capability SHALL retain its existing operations.

#### Scenario: Omit or substitute an implementation

- **GIVEN** two implementations supply explicit definitions of the selected member
- **WHEN** a provider omits one, duplicates one or substitutes an unrelated definition with the same name
- **THEN** the host rejects the proposal before review and preserves all files

#### Scenario: Change a qualifier without changing the member name

- **WHEN** the provider proposes replacing `Engine` with `Control` in `<Motor as Engine>::reset`
- **THEN** the host permits the repair only for a verified use of the moved member that reaches its matching definition
- **AND** an edit to a qualifier on an unrelated use or a query outside the verified subtrees blocks approval

#### Scenario: Load a component without support for related moves

- **WHEN** the installed component supports single declaration moves only
- **THEN** the outline and agent retain those moves, omit trait member moves and reject direct requests for them

### Requirement: Supply rules on a format type

A format plugin SHALL be able to declare invariants and action preconditions on local types in its manifest's `tags` map
using the project rule syntax. Ardent SHALL qualify owners in the plugin namespace, validate the declarations and check
preconditions before edits and report invariant failures after edits in project and single-file browsing. A package
without rules SHALL retain its current behavior.

#### Scenario: Edit the same file through two entry points

- **GIVEN** a format plugin declares an invariant that requires a section to keep at least one child
- **WHEN** a reader removes its last child in a project or a single-file browser
- **THEN** both entry points save the edit and report the same qualified rule and section

#### Scenario: Load a malformed plugin rule

- **WHEN** a format manifest supplies a precondition with a missing message
- **THEN** Ardent identifies the package, type, action and invalid rule and refuses to use the invalid declaration

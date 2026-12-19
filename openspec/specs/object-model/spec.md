# object-model Specification

## Purpose

Let a Rust application define its own types and resolve an instance's inherited members, typed values and origins in
memory. Ardent uses the same public interface with its own declarations and source facts.

## Requirements

### Requirement: Resolve an instance independently

An application SHALL be able to declare entities, supply a base, ordered tags and local contributions, and inspect the
resulting instance using only the model crate. Resolution SHALL require no outline, terminal, plugin runtime, project
files or expression evaluator.

#### Scenario: Run the standalone example

- **WHEN** a caller runs the example without an Ardent installation or project
- **THEN** it resolves two independently declared properties named `priority`, a named child and an inherited action
- **AND** it reads a native `Money` value and inspects a composite `Employee` declared at runtime

### Requirement: Preserve declaration identity and origins

The model SHALL visit the base and then tags in order, visiting each ancestor once before its descendants. It SHALL keep
members with different declaring owners distinct. For each member it SHALL report its owner and the first direct base or
tag through which the receiver reached it. It SHALL identify the sources of the effective value separately.

#### Scenario: Reach a declaration twice and override it through the second tag

- **GIVEN** `urgent` and `review` both inherit `⁘issue.priority` and supply 3 and 5 respectively
- **AND** `review` declares its own `⁘review.priority` with value 2
- **WHEN** a ticket with tags `urgent` then `review` resolves its properties
- **THEN** it has one `⁘issue.priority` declared by `issue`, first reached through `urgent` and valued at 5 from
  `review`
- **AND** `⁘review.priority` independently has value 2
- **WHEN** the ticket sets `⁘issue.priority` to 0
- **THEN** only its value and value source change, to 0 and the ticket

#### Scenario: Detect a cycle across both forms of inheritance

- **WHEN** a caller makes `A` inherit from `B` by base and `B` inherit from `A` by a tag
- **THEN** resolution reports a cycle identifying the affected entity and returns no partial inheritance result

#### Scenario: Check an empty property's type

- **GIVEN** a property declares a type whose base or tag chain contains a cycle
- **WHEN** a caller resolves the receiver before assigning a value
- **THEN** resolution reports the cycle

#### Scenario: Check nested declarations without a value

- **GIVEN** the prototype chain for `Person` contains a cycle
- **WHEN** a caller resolves an empty list of people or a record with an absent optional `Person` field
- **THEN** resolution reports the cycle in both cases
- **AND** an optional field referring to its own record type remains valid when its prototype chain has no cycle

### Requirement: Register value types through one interface

Every value type SHALL be an entity. The crate SHALL expose a `Value` carrying the concrete type and a `ValueType` trait
for built-in, native Rust, runtime-defined and externally supplied types. The trait SHALL define validation, typed
equality, parsing, formatting, access to declared fields and one fixed intrinsic default, which may be absence. The
declared type's `property-base` SHALL select the property's prototype independently of the concrete value.

#### Scenario: Use a native type

- **GIVEN** a caller registers a Rust `Money` struct with amount and currency fields
- **WHEN** it reads an inherited budget of 25 USD
- **THEN** it can read the original amount and currency as a `Money` value and inspect the two fields
- **AND** parsing the formatted value yields an equal value, while 25 EUR compares unequal

#### Scenario: Validate both values before comparing them

- **GIVEN** a record can hold another record of its own type
- **WHEN** a caller compares two valid records with 31 levels, including the outer record
- **THEN** the model compares their contents
- **WHEN** either operand has 32 levels or lacks a required field
- **THEN** comparison reports the validation error even if the other operand has a different type

#### Scenario: Reject an invalid declaration consistently

- **GIVEN** a property declares union on a scalar, an invalid explicit default or a missing property prototype
- **WHEN** a caller resolves, assigns, requests a default, encodes or decodes that property
- **THEN** each operation reports the declaration error and leaves the property unchanged

#### Scenario: Reject a broken prototype graph on the declaring owner

- **GIVEN** `issue.priority` declares a valid Integer property but a base or tag of `issue` leads to a missing entity or
  a cycle
- **WHEN** a caller resolves `issue`, assigns a priority, requests its default, encodes it or decodes it
- **THEN** each operation reports the missing entity or cycle

#### Scenario: Request a default separately from reading a value

- **GIVEN** a number type defaults to 0 and a property of that type has an explicit default of 5
- **WHEN** a caller reads that optional property with no contributions
- **THEN** the effective value is absent
- **AND** requesting a default returns 5 without creating a local contribution
- **AND** requesting a default for another unconstrained property of that type with no explicit default returns 0

#### Scenario: Keep integer bounds on the Ardent property

- **GIVEN** an Ardent integer or integer list property accepts integers from 1 through 10
- **WHEN** a caller tries to register the bounded type as a shared type
- **THEN** registration fails without changing the catalog
- **WHEN** the caller registers the unconfigured type and validates input with the configured property
- **THEN** the property accepts 1 and 10 and rejects 0 and 11 for both scalar values and list items

#### Scenario: Register the contributing tags of an Ardent type

- **GIVEN** a project extension adds `system.Number` and an optional tag to `system.Integer`
- **WHEN** a caller registers both types in an independent model
- **THEN** a Number property accepts an Integer value and an Integer property rejects a Number value
- **AND** the optional tag contributes no inherited constraints

#### Scenario: Adapt an external type

- **GIVEN** a provider's date type has a date property prototype and defines absence as its intrinsic default
- **WHEN** a caller declares a property of that type with no explicit default
- **THEN** it inherits from the date property prototype and a request for a default yields absence
- **WHEN** the provider rejects a change to an existing date
- **THEN** the caller receives the validation error with its cause and the previous date stays intact

### Requirement: Define composite types at runtime

Callers SHALL be able to define named composite types and typed fields from data without compiling new code. Types SHALL
inherit field declarations and constraints through the same prototype relationships as other entities. A concrete value
SHALL satisfy its local and inherited constraints.

#### Scenario: Inspect fields inherited through several paths

- **GIVEN** `Person` declares a required string `name` and `Contactable` declares a required string `email`
- **AND** `Taxpayer` declares a string `tax_id`
- **WHEN** a caller defines `Employee` with base `Person`, tags `Contactable` and `Taxpayer`, and a required integer
  `employee_id`
- **THEN** it can inspect all four fields with their types and declaring owners
- **AND** an employee missing `email` or carrying a string `employee_id` fails validation at the offending field

### Requirement: Accept nominal subtypes

A property SHALL accept its declared type and any concrete type that inherits from it transitively through `base`,
`tags` or both. Only value types SHALL qualify as supertypes. Matching fields alone SHALL confer no compatibility.
Assignment SHALL preserve the concrete type and all its fields and validate the value against the concrete type and the
receiving property's constraints.

#### Scenario: Substitute an employee

- **GIVEN** `Employee` has base `Person` and tags `Contactable` and `Taxpayer`, all registered value types
- **WHEN** a caller assigns an employee to properties declared as each of those three types
- **THEN** all three accept it and each read retains the `Employee` type and `employee_id`
- **AND** the property declared as `Person` keeps the property prototype selected by `Person`

#### Scenario: Follow a mixed path

- **GIVEN** `Manager` has base `Employee` and `Employee` inherits `Contactable` through a tag
- **WHEN** a property declared as `Contactable` receives a manager
- **THEN** it accepts the manager and retains its concrete type

#### Scenario: Enforce a native ancestor's validator

- **GIVEN** a native `Nonempty` type rejects empty text and `Name` inherits that type through a base and a tag
- **WHEN** a caller assigns an empty `Name` to a `Nonempty` property
- **THEN** the assignment fails and the previous value remains intact

#### Scenario: Check an employee with a different native representation

- **GIVEN** a native `Person` stores a name as a string and a runtime `Employee` record inherits that field
- **WHEN** a caller assigns an employee named Ada and then tries to replace her with one whose name is a single space
- **THEN** the native ancestor's validator rejects the blank name and the property still holds Ada

#### Scenario: Check the entire employee even in a person property

- **GIVEN** a property declared as `Person` holds a valid employee
- **WHEN** a replacement employee lacks the inherited required `name` or its own required `employee_id`
- **THEN** the model rejects the replacement, identifies the missing field and preserves the previous employee

#### Scenario: Refuse incompatible assignments

- **GIVEN** a property declared as `Employee`
- **WHEN** a caller assigns a plain `Person` or a record of an unrelated type with all the same fields as `Employee`
- **THEN** the model rejects the assignment and preserves the previous value

#### Scenario: Distinguish an ordinary tag from a supertype

- **GIVEN** `Employee` also inherits from a classification tag that defines no value type
- **WHEN** a caller tries to declare a property with that tag as its type
- **THEN** the model rejects the declaration

#### Scenario: Preserve the element type of every inherited list

- **GIVEN** a list type inherits lists of `Person` and `Contactable`
- **WHEN** it declares the element type `Employee`, which inherits both
- **THEN** values of that type can fill either list property
- **AND** a subtype declaring `String` elements fails validation even for an empty list

#### Scenario: Reject an incompatible intermediate list

- **GIVEN** `Contacts` inherits `People` through a tag but its item type `Contactable` does not inherit `Person`
- **AND** `Staff` inherits `Contacts` and declares `Employee` items that inherit both `Person` and `Contactable`
- **WHEN** a caller assigns an empty or populated `Staff` list to a `People` property
- **THEN** the model rejects the assignment and identifies the incompatible `Contacts` declaration

### Requirement: Preserve concrete values through serialization

Serializing and reading a property in memory with the same type declarations SHALL preserve the declared type, concrete
type and all field values. Reading an unknown or incompatible concrete type or an invalid payload SHALL report an error
without substituting a value of the declared type.

#### Scenario: Round-trip a subtype through a base property

- **GIVEN** a `Person` property contains an `Employee` named Ada with `employee_id` 42
- **WHEN** a caller serializes the property and reads it back in memory
- **THEN** the property is still declared as `Person` and the value is still an `Employee` with name Ada and ID 42
- **AND** every inherited field retains its type and value

#### Scenario: Reject a payload that no longer matches the catalog

- **GIVEN** a serialized `Person` property contains an `Employee`
- **WHEN** the receiving catalog lacks `Employee` or its `Employee` no longer inherits from `Person`
- **THEN** the caller receives an unknown type or incompatible type error respectively

#### Scenario: Bound nested values before writing

- **GIVEN** a record can have another record of its type as an optional field
- **WHEN** a caller formats or encodes a value with 31 levels, including the outer record
- **THEN** both representations round-trip
- **AND** both operations reject a value with 32 levels before returning any output

#### Scenario: Preserve a native type's private representation

- **GIVEN** a native type stores a vector internally and declares no list item type
- **WHEN** a caller encodes and decodes that value
- **THEN** the model uses the type's formatter and parser and rejects a payload encoded as a model list

#### Scenario: Preserve floating-point samples in an Ardent number list

- **GIVEN** a property requires floating-point samples and accepts `[1.0,-0.0,1.5]`
- **WHEN** a caller encodes and decodes that list
- **THEN** all three samples remain floating-point values, including the negative zero
- **AND** typed equality still treats `1` and `1.0` as equal

#### Scenario: Reject raw Ardent values that decoding would change

- **GIVEN** an Ardent integer fits in `i64` or a range has the spelling `02..05`
- **WHEN** a caller supplies the integer as a raw `Unsigned` or the range as raw text
- **THEN** assignment and encoding reject the value
- **AND** parsing the input first gives an `Integer` or the range `2..5`, each of which survives decoding unchanged

#### Scenario: Preserve concrete items in an Ardent list

- **GIVEN** a registered Ardent string list contains a value of a string subtype
- **WHEN** a caller requests plain JSON array text
- **THEN** formatting reports that the array cannot represent the subtype
- **AND** encoding and decoding the property in memory preserves the subtype

### Requirement: Override a composite as one value

The model SHALL check a field edit against the field declaration before rebuilding a composite. The replacement SHALL
preserve the edited field's concrete type or omit the field if the caller removed it. The model SHALL validate the
complete candidate before replacing the whole value on the receiver. A rejected edit SHALL leave both the receiver and
the ancestor unchanged. Restoring inheritance SHALL remove the complete local override.

#### Scenario: Reject an incompatible field even when the Rust representation matches

- **GIVEN** a native `Person` and its required `String` field `name` both use Rust strings
- **WHEN** a caller edits `name` with a `Person` value or a string with an unregistered type
- **THEN** the model rejects the edit before calling `ValueType::replace_fields`
- **AND** neither an ordinary receiver nor a named child gains a local override

#### Scenario: Preserve a field subtype during an edit

- **GIVEN** `Name` inherits from `String` and a person declares `name` as a `String`
- **WHEN** a caller edits `name` with a `Name` value
- **THEN** a runtime record retains `Name` through encoding and decoding
- **AND** if a native implementation returns a plain `String`, the edit fails without creating a local override

#### Scenario: Keep inherited and local employees independent

- **GIVEN** a ticket inherits an employee named Ada with ID 42
- **WHEN** it changes the name to Eve and the ancestor later changes the ID to 43
- **THEN** the ticket still holds Eve with ID 42 and the ancestor holds Ada with ID 43
- **WHEN** the ticket tries to clear the required ID
- **THEN** the edit fails and Eve still has ID 42
- **WHEN** the ticket restores inheritance
- **THEN** it reads Ada with ID 43

### Requirement: Resolve local and inherited contributions

The model SHALL distinguish omission, an explicit clear and a local value. Replacement SHALL use the last contribution
in prototype order, with the receiver last. A clear SHALL mask earlier values under replacement. List union SHALL keep
the first occurrence of each item by typed equality, ignoring absent contributions and preserving local lists. The model
SHALL reject union on a scalar.

#### Scenario: Reject a contribution to an unrelated sibling

- **GIVEN** an entity has no connection to `issue` through its base or tags
- **WHEN** its initial values set or clear `issue.priority`
- **THEN** resolving it alongside `issue` rejects the contribution just as direct assignment would

#### Scenario: Clear and restore a replacement

- **GIVEN** a receiver inherits a list and has no local contribution
- **WHEN** it stores an empty list
- **THEN** its effective value is a present empty list
- **WHEN** it explicitly clears the property and an ancestor changes its list to `[b, b]`
- **THEN** the property stays absent until restoration exposes `[b, b]`

#### Scenario: Combine typed items

- **WHEN** an ancestor supplies `[1, 2]` and the receiver supplies `[1.0, 3, 3]` to a Number list using union
- **THEN** the effective list is `[1, 2, 3]` with both contributors identified and the receiver's list is unchanged
- **AND** clearing the local contribution leaves `[1, 2]`
- **AND** a union with no contributions is absent while a single empty list yields a present empty list

#### Scenario: Compare records by their typed fields

- **GIVEN** two records of the same type differ only in the sign of zero in a Number field
- **WHEN** a list combines them by union
- **THEN** it keeps the first record with the original sign of zero
- **AND** the same rule applies to a zero inside a list field
- **AND** records whose built-in lists contain the same distinct items in different orders remain distinct
- **AND** records with different qualified field names or different concrete field types remain distinct

#### Scenario: Respect custom equality for unordered pairs

- **GIVEN** a pair type treats two items in either order as equal
- **WHEN** a list inherits `[[1, 2]]` and adds `[[2, 1], [1, 3]]` by union
- **THEN** the result is `[[1, 2], [1, 3]]`, preserving the order of the first pair

#### Scenario: Check the combined list

- **GIVEN** a property allows at most one item and inherits `[1]`
- **WHEN** a local contribution of `[2]` makes its union exceed that limit
- **THEN** reading that property reports the constraint failure and independent properties remain readable

### Requirement: Resolve named children and scoped defaults

The model SHALL combine inherited direct child declarations by name and retain their contributors. For a matching child
it SHALL merge defaults per applicable property in prototype order. A child's local override SHALL take precedence over
the scoped default, which takes precedence over an ordinary inherited replacement value.

#### Scenario: Override one default on a shared child

- **GIVEN** two tags require a child named `note` and supply priorities 3 and 5 in that order
- **AND** the first tag also supplies a description
- **WHEN** the caller resolves a matching child that declares both properties
- **THEN** it sees one child declaration with both contributors, priority 5 from the second tag and the first
  description
- **AND** a local priority of 0 on the child overrides only its priority
- **AND** a child without the priority declaration gains no priority from the default

#### Scenario: Edit the composite displayed on a matching child

- **GIVEN** a parent supplies Ada with employee ID 42 for a named child whose prototype supplies John with ID 7
- **WHEN** the caller edits the child's name to Eve
- **THEN** the child has Eve with ID 42 and restoring inheritance returns Ada with ID 42

### Requirement: Accept typed results from the caller

The model SHALL accept a caller's calculated result separately from local and inherited inputs. It SHALL distinguish a
present value, successful absence and failure with a cause. A result SHALL leave the local contribution intact.

#### Scenario: Inspect a calculated value and its input

- **GIVEN** a receiver has a local contribution of 4
- **WHEN** the caller supplies 8 as the formula result
- **THEN** the effective value is 8 with the formula as its source and the local contribution remains 4

#### Scenario: Reject an invalid supplied value

- **GIVEN** a local Integer property holds 4 and accepts values up to 10
- **WHEN** a provider supplies a String or an Integer with a Boolean payload, or a formula supplies 11
- **THEN** reading the property reports an error for that property and identifies the source of the calculation
- **AND** its local input remains 4 and other properties remain readable

#### Scenario: Preserve the distinction between absent and empty

- **WHEN** a caller supplies `false`, `0`, `""` and `[]` to properties of the corresponding types
- **THEN** all four are present
- **WHEN** it supplies successful absence for a property with a default
- **THEN** the property is absent without a fallback
- **AND** supplying a failure instead exposes the error without changing independent results

### Requirement: Report action declarations and obligations

The model SHALL identify inherited action choices by action and target, retain every grantor and report any local
`enabled` setting. It SHALL report each required property with its contributors and each rule by declaring owner and
local name, including the action for a precondition. These results SHALL confer no execution authority.

#### Scenario: Inspect a disabled action reached through several paths

- **GIVEN** two tags grant the same action on the same target and share an ancestor that declares a precondition
- **WHEN** the receiver disables the action locally
- **THEN** the caller still sees one declaration with both grantors, the local restriction and one inherited
  precondition
- **AND** another grant does not discard the restriction or precondition

#### Scenario: Retain distinct obligations

- **WHEN** two tags require the same qualified property and each declares a rule named `progress`
- **THEN** the caller sees one requirement with both contributors and two independently identifiable rules

#### Scenario: Reject a requirement available only on a sibling

- **GIVEN** `other` requires `issue.priority` but has no prototype path to `issue`
- **WHEN** a caller resolves a receiver with `issue` and `other` in either order
- **THEN** resolution reports the unavailable property

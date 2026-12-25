# Building the plugins

Run the commands below from the repository root. The release components use Rust 1.96.0 and WASI SDK 34. Set
`WASI_SDK_PATH` to the unpacked SDK. Its C compiler builds tree-sitter and its grammars.

```sh
rustup toolchain install 1.96.0 --target wasm32-wasip2
python3 guests/build.py
```

For a byte-for-byte rebuild, use the same checkout, registry and toolchain paths. Cargo includes paths in crate hashes,
so builds in different directories can produce different component bytes.

Use a Python environment with `wasmtime==51.0.0` to package the components. The packager reads the Markdown, Rust and
YAML format plugins’ `describe` exports and the `markdown-task` stored view plugin’s `info` export. It also checks the
datetime value plugin’s `describe` export. Each bundled guest’s `package.json` supplies its namespace and any additional
declarations for the generated `plugin.yaml`. The packager stages all five packages before updating `plugins/`. The Rust
package includes the parser-limit documentation from `guests/rust/README.md`.

Use `base` for direct inheritance in a package manifest. For example, Rust's rename command declares
`"base": "lsp.rename"`. Members and arguments use `type` for their values, as in
`"deadline": {"type": "datetime.DateTime"}`.

A format package can list local type names under `list-items` in its `package.json`. For example, the Markdown guest
declares `"list-items": ["item", "checkbox"]`. The host attaches `#utils.li` to those structural types and counts them
together under each parent. The package declares its own node types through its component as usual.

To offer a language-server command, declare its local name, shared prototype and granting types in the format's
`package.json`. For example, this declaration grants rename to Rust modules and functions:

```json
"language-server": {
  "language": "rust",
  "executable": "rust-analyzer",
  "commands": {
    "rename": {
      "base": "lsp.rename",
      "granted-by": ["mod", "fn"]
    }
  }
}
```

The command `>rust.rename` inherits from `#system.command` through `>lsp.rename`. The action `@rust.rename` inherits
from `#system.action` through `@lsp.rename`, which declares `applyWorkspace(arguments)` as its `call`. The package’s
`granted-by` list names the selected node types that grant the action. Ardent qualifies them with the scanner namespace
and shows them in `system.action.granted-by`. An optional `parent-types` list restricts the selected node’s immediate
parent. Rust rename has no parent restriction. The shared command declares the identifier target and defines `new-name`
in its ordered argument list as a required string. Ardent uses that argument for each invocation. See
[`shared/lsp-commands.yaml`](shared/lsp-commands.yaml) for the shared declarations. Ardent resolves the server
executable from User Settings or the bundled Rust default. A project copy of the package cannot select a process.

### Move permissions

Declare the types an eligible parent accepts in `⁘system.node.receives`, a `List<Tag>` on the parent prototype. For
example, a project tag with `base: system.node` and `fields: {system.node.receives: [demo.item]}` permits receipt of an
existing `demo.item`. The file root uses the selected scanner's declarations. A grant to create an empty child does not
authorize receipt. Sibling placement needs only the source move permission.

For a semantic move, declare the command on the provider prototype and grant the underlying workspace action separately.
A reference such as `>rust.move` makes the command discoverable. Execution also needs `@rust.move`, the enabled source
`@move-node` action and the destination's receipt permission. Changing a dependency's or field's visibility requires its
own property edit grant.

Export `source-relocation` to support a change of parent. Return local parent and child types from `receipts`. The host
qualifies them in the format namespace. Return the complete scanned range from `select` and specify whether the
selection supports structural placement, a local semantic command, or both. Return no selection for unsupported nodes.
The parent in `insert` is a zero-based scanner index. An absent parent denotes the file root. The offset addresses the
original bytes. Only whitespace may surround the transferred text. The host checks both outlines after applying all
replacements to the same snapshot. Older components can omit the export.

Semantic providers also export `semantic-relocation`. In `eligible`, check the candidate destinations against a single
project snapshot. Return one Boolean per request in the same order. The host checks both endpoints again when preparing
the move and calls `eligible` for the requested destination even when the caller skips the picker.

Expose the declaration’s name range through the source property edit for `⁘system.root.name`. Include a reference query
for that exact range. This lets the host check that the server looked up callers of the selected declaration. Request
declarations, definitions and references within the selected declaration through `queries`. Each location names a
project file and a half-open UTF-8 byte range. The host negotiates the server encoding, binds replies to the current
documents and rejects duplicate or out-of-scope locations. In `prepare`, cite the binding that requires each repair and
explain visibility changes. Return a conflict when the language or project forbids access. The host verifies property
grants and checks the bindings again on the projected documents. Neither export can run a server command or write a
file.

Use a definition query to keep a call bound to its implementation. Use a declaration query as well when the language
requires a separate declaration in scope. For example, Rust can need a trait import after a move. If the server lacks
declaration support, the host requests the definition and the projected call must still resolve. Set the plan’s `syntax`
to the language’s path separator, identifier escape, import keyword and anonymous alias clause. Use an empty string for
an absent escape or alias. A repaired path must end with the resolved identifier.

If the provider adds or removes imports, declare `import-keyword` on its Move command in the package manifest. The host
checks this value against the plan before accepting an import edit.

The Rust package declares `move-engine: rust` on its `lsp.move` command. The host requires this check even for older
Rust packages that omit the key. It rejects the key on other commands and packages. Only Ardent can start the bundled
worker. The guest cannot supply a worker path, arguments or input files. Keep the relocation plan and its grants
independent of the worker, which can reject a proposed move but cannot add edits. Propose repairs for the paths and
visibility of named dependencies. Leave the types exposed by those dependencies to the worker. A signature can name a
private alias for a type that callers may use.

Insert each dependency import as a single directive on its own line inside the selected declaration, before the use that
needs it. Return an empty insertion range in the original file. In `dependency-import`, give the imported identifier's
half-open UTF-8 byte range from the start of the replacement text. The host checks that the identifier names the owner
of the resolved member and that the import still resolves to that owner after the move.

To remove a private import, request both `definition` and `dependency-references` at the use in the selected code. Use
`remove-import` with the range of the whole directive, an empty replacement and the identifier range relative to the
start of the directive. Cite the use as evidence. The server must identify the declaration, the imported name and the
uses in the selection. The host rejects removal if any other uses remain and checks the surviving references after
projection.

In `visibility`, supply the qualified key of the provider property that controls access. The host translates the key to
the scanner namespace and checks the owning node's grant, edit range and replacement bytes.

### Move a trait declaration with its definitions

The optional `source-related-moves` world in `wit/related-moves.wit` lets the Rust component check the explicit
definitions paired by the worker. The host calls `propose` once per source and destination file pair. Parse each
document once. Each request pairs the definition’s name range with the receiving block’s `impl` keyword range. Return
one transfer per request, in order, giving the item range and the insertion offset before the block’s closing brace. Use
UTF-8 byte offsets in the original documents. Reject the entire batch if any pair is invalid. A component without this
export keeps its single-declaration moves.

The host checks each proposal against the scanned node, including its attached documentation and attributes, and the
parent’s receiving boundary. Each definition needs both Move grants and its destination must accept the child type. Only
then may the component request bindings inside the definition. An inherited default contributes to the review without a
transfer.

In `query-batch`, parse the workspace once. Reuse file-wide checks and visit each selected range with its attached
attributes and ancestors. Return one group of binding queries per request, in order, starting with the trait
declaration. Check each destination. The host checks that each group requests references to its own declaration or
definition, stays inside that subtree and fits the combined query limit. Skip dependency reference queries for moves
within a module. For moves across modules, look up private imports once per source module.

Set `needs-repairs` only for transfers that cross modules and need dependency checks. The host still verifies every
group’s bindings. For each destination, the host sends the marked transfers and their answers to `prepare-batch`. Parse
the workspace once, check each destination and return one plan per transfer in request order. The host checks each
repair against that transfer’s answers. Leave references to the moving member to `callers`. If a default and an override
need the same visibility change, the host checks both requests and applies the edit once.

In `callers`, parse the original file once. Return one repair per request in order. Reject the batch if any identifier
or repair is invalid. For a qualified use, return the range of the old trait path and its replacement. For a method that
needs an import, return the insertion point before the enclosing module item. If the worker proves that a private import
serves only the moved member, the host supplies the imported name instead. Return the range of that private import. For
`remove-import`, return empty text and reject any request that does not identify a standalone private import. For an
insertion or replacement, supply a single anonymous import such as `use crate::control::Control as _;` with a trailing
newline. Use the path visible from that caller, including a local dependency’s alias or a public re-export.

The host compares each range with the worker’s evidence, checks the command’s import keyword and verifies that the new
path resolves to the destination trait. Ardent rechecks the combined result and the affected implementations before
publication and recovery.

### Move between generic implementations

The optional `source-move-parameters` export receives the source bytes, the selected function range, pairs of enclosing
parameter declarations and the resolved use ranges that need new names. Each pair identifies the name in the original
block and its counterpart in the destination block. All ranges use half-open UTF-8 byte offsets in the original
documents. Match each use to a pair and return the proposed substitutions. The host checks the full set against the
worker’s evidence and reads the new spelling from the destination. If a component lacks this export, the outline and
agent omit destinations that require substitutions. Moves that preserve all parameter spellings remain available.

### Rust rename

The Rust component also exports `source-rename-shorthands`. It identifies the source ranges that expand or contract a
record field when the new field name and the local binding would otherwise change meaning. The host checks these edits
against independently resolved symbol references before review. The Rust component also exports `source-rename-bindings`
to check for local macro uses that the server may omit when renaming a parameter. Parameter rename requires this export.
For a project with an older bundled Rust package, run `ardent update` to install the current component.

Two format packages can share a scanner namespace when their node types have distinct IDs. Each source file uses its own
scanner's file-root layout and action grants. The Commands outline lists each package's commands under its name.

If the server uses files besides source files to resolve symbols, list their patterns in
`language-server.workspace-files`. The Rust package includes Cargo manifests, lockfiles, Cargo configuration and
toolchain files. Patterns follow the same rules as the format's `files` list.

Use the format package's `tags` map to add prototypes and computed properties to a type the component declares. Key the
map by the type's local name. Under that name, list qualified prototypes in `tags` and give each computed property's
qualified name and expression in `computed`. The Markdown package attaches `utils.check-counter` to `list`. Its
conditional label has two parts. The `when` CEL predicate tests whether the total is nonzero. The `template` string is
`$label [${checked-count}/${item-count}]`. A false condition supplies an empty label, so the list shows its ordinary
label. Its `checkbox` type inherits `utils.checkbox` and supplies the Boolean `utils.checkbox.is-checked` from its own
source property. Another format can supply the same property to use the counter. A list with two checked boxes out of
three displays `[2/3]` after its ordinary label.

```sh
python guests/package.py target/guests/wasm32-wasip2/release plugins
```

The computed component takes the declaration scope and input types from the host. It checks the source with `cel-core`
and runs it with `cel`. Keep both on the same source. Supply the same environment for every expression in a scope. CEL
requests `node`, its alias `entity`, `children` and `descendants` through the variable resolver. It also resolves
qualified declaration names against the catalog. A formula gets a handle to its contribution as `this`. Each evaluation
owns one handle per node and map kind. The `outline` reply lists node indices. The guest uses `node-fields` to read
fields such as `name` and `source_range` on demand. A child and the same node in `descendants` share these fields and
their view map. Their property maps can differ.

Register node functions and contribution operations from the same contracts used by the checker. Bind `listPosition`,
`sourceRange` and format functions to `ardent.Node`. Keep `this` usable as a map and check its identity when `replace`
or `union` runs. Preserve both kinds of receiver through indexing and collections.

Use the same numeric rules for checking and execution, including unary minus. An Integer property can supply a signed or
unsigned value. Negating an unsigned integer produces a signed result. Compare either representation with a double
without rounding the integer.

Call `read-map` with `contains` for `in`. The host reports whether the key exists, along with any error, pending
calculation. The marker `1` fits even when the value occupies one byte. Cache the membership result until a `key` or
`remaining` request supplies the entry. Only the loaded entry can supply its value.

For iteration, size or equality, use `remaining` with the sorted keys whose values the guest has loaded. The guest
merges cached entries with the remaining entries and checks stored values when a rule reads the whole map. The initial
input and the maps share one 1 MiB allowance. Charge each entry once, replacing any earlier membership charge when the
value arrives. Every transfer consumes execution fuel. Discard the handles when the evaluation ends.

Use the same public keys for membership, direct lookup and iteration. For a local property such as `self.note`, expose
the qualified name and, where it resolves to the same property, the short name `note`. Keep the view entry ID private.

Keep provider errors with the affected map or key until CEL reads it. Return the original cause and the path of property
names through which the error reached the caller. Report whether a formula read its own contribution. A tag can defer
that input to its instances. A skipped branch consumes no value.

Bind a rule's `entity` to the current `ardent.Tag` or `ardent.Node` with its effective properties. Access a field by
name or string index. Use `node.properties` and `node.views` for iteration and membership. A provider receives the
private node index only when its function runs. Precondition arguments can contain native `ardent.Property`,
`ardent.Tag` and `ardent.Action` declarations. Compare a property with `property(task.count)`. For a hyphenated key use
`property('utils.checkbox.is-checked')`.

A format can export the optional `source-node-functions` world. In `describe`, give each function a local CEL
identifier, a description and its return type (`integer`, `boolean` or `text`). A function takes one outline node.
Formulas use the package name as the function namespace, with hyphens written as underscores. A tag namespace override
preserves the function name.

On the first call to a function for an opened document, Ardent calls `evaluate(name, source)` with that document's
bytes. Return each applicable scanner node index once with its typed result. Omit nodes outside the function's domain.
Ardent reuses the results for the current evaluation and reports an error on a call for an omitted node. Markdown
exposes `markdown.headingLevel(node)` this way. Its manifest declares the call as the formula for
`markdown.heading.level`.

The browser embeds the CEL evaluator for computed properties. After changing its source or WIT interface, rebuild the
guests with `python3 guests/build.py`. The workspace build keeps the plugins' shared features in the `release` profile.
The `evaluator` profile uses link-time optimization to keep formula compilation within the WebAssembly fuel limit. Cargo
caches the profiles separately. Copy the component from the `evaluator` directory into the host crate.

```sh
cp target/guests/wasm32-wasip2/evaluator/ardent_computed_component.wasm crates/ardent-format/src/runtime/computed.wasm
```

The CLI integration tests use a scanner-only component to check compatibility with existing plugins. When the test
scanner changes, copy its rebuilt component to the fixture directory.

```sh
cp target/guests/wasm32-wasip2/release/test_scanner.wasm crates/ardent-cli/tests/components/test-scanner.wasm
```

Build the separate Move fixture with its optional exports. Keep the scanner-only fixture for compatibility tests.

```sh
cargo build --locked --release --manifest-path guests/Cargo.toml --target-dir target/guests \
  --target wasm32-wasip2 -p test-scanner --features move-provider
cp target/guests/wasm32-wasip2/release/test_scanner.wasm crates/ardent-cli/tests/components/test-move.wasm
```

Build the creation fixture separately. It echoes the inputs that reached the component, including omitted values.

```sh
cargo build --locked --release --manifest-path guests/Cargo.toml --target-dir target/guests \
  --target wasm32-wasip2 -p test-scanner --features creation-provider
cp target/guests/wasm32-wasip2/release/test_scanner.wasm crates/ardent-format/tests/components/test-creation.wasm
```

The `test-view` fixture calls the stored view host's `outline-of` and `backlinks` imports. After changing it, copy its
rebuilt component into the host tests.

```sh
cp target/guests/wasm32-wasip2/release/test_view.wasm crates/ardent-format/tests/components/test-view.wasm
```

Run the native guest tests with Cargo. Run the packaging tests in the same Python environment used to build the
packages.

```sh
cargo test --locked --workspace --manifest-path guests/Cargo.toml --target-dir target/guests
python -B -m unittest guests.test_package
```

## Stored view properties

The `markdown-task` component uses the `editable-stored-view` world in `wit/view/view.wit`. Its base `stored` interface
reports package metadata, checks fields, and provides a summary. The optional `inline-properties` export receives the
checked fields, the format namespace, and the source properties of the anchored node. For a Markdown checkbox with a
stored deadline it returns a `deadline` display value with `inline` set to true. A stored view can call
`outline-of(file)` to read a tracked file’s current outline. It can call `backlinks(target)` to get the view name,
anchor and summary of each stored entry that references that node path. Each query shares the calling guest’s fuel
budget and accepts a result of up to 64 MiB. Keep a summary independent of its own backlinks. Ardent computes summaries
in memory and reports any that still change after 32 rounds. A failed summary appears as empty text. The project
backlink snapshot has a 64 MiB budget for rows and expanded summaries. Sync saves the fields returned by `check` in
their returned order and rebuilds references from those fields. A normalizer must produce stable fields when called
again on its own output.

To supply a property on an existing format type, declare a mixin in the view package's `tags` and name the type in
`applies-to`. For example, `guests/markdown-task/package.json` declares the local tag `task`, applies it to
`markdown.checkbox`, and declares its `deadline` property. The view and format packages both use the `markdown`
namespace. Ardent applies this contribution only while the view plugin is enabled.

To allow edits, declare the stored field in `writable_fields`. The Markdown task package declares
`writable_fields: {deadline: date}`. Export the optional `property-edits` interface. Its `bindings` function receives
the same arguments as `properties`. Return the zero-based row index within this entry's contribution and the key of the
stored field for each writable row. Omit source and computed rows. Ardent checks each binding against the package
declaration. For an unset declared property, Ardent validates the first value and checks the resulting row binding
before saving it in an anchored entry.

The host calls `validate` with the field key and the draft text. Return the accepted text or a reason for rejecting it.
Keep the existing `check` suitable for reading old entries. For example, a reader can open a deadline stored as `Friday`
and replace it with a calendar date such as `2028-02-29`.

## Value plugins

A `kind: value` package exports `ardent:value/provider@0.1.0` from [value.wit](../wit/value/value.wit). Declare
dependencies by installed name and kind in `package.json`. For example, `markdown-task` uses
`"dependencies": {"markdown": "format", "datetime": "value"}`. It owns the view entry and delegates date validation to
the provider of `datetime.DateTime`.

Return the manifest name and version from `describe`. Each type has a local name, an entry hint, ordered fields with
required flags and unique operation names. The qualified name, including the package name and dot, fits in 60 bytes. Use
`property-base` to name a local prototype for properties that hold this type. For example, `datetime` supplies
`date-property`. The host registers `#datetime.DateTime` with base `#system.type` and `#datetime.date-property` with
base `#system.property`. Omit the specialization with `None` to use `#system.property` directly. Keep prototype names
distinct from type names.

Export `ardent:value/defaults@0.1.0` alongside the provider to declare intrinsic defaults. Return exactly one pair per
local type name from `describe-defaults`. Use `some(text)` for a fixed canonical value and `none` for absence. Ardent
checks each value with your parser. Empty text is still a value. A provider without this export supplies absence for
every type. The datetime plugin returns `none` for DateTime, so it never invents a deadline.

Each operation takes and returns one value of its declaring type. Use distinct CEL function names across providers.

Parse a canonical string into the same text and one optional string per field in declaration order. Supply every
required field. Return an error for invalid input. The host checks both the draft and the text the view will store. For
example, `datetime` uses Jiff to validate Gregorian dates and step across month and year boundaries. It parses
`2028-02-29` into a date with no time. Both `nextDate` and `previousDate` preserve any supplied time.

The host instantiates the component with memory and fuel limits and no filesystem imports. It checks operation results
by parsing their text again. CEL calls also consume the formula's fuel budget.

## Property commands

Use the `command-plugin` world in [value.wit](../wit/value/value.wit) to add the optional `ardent:value/commands@0.1.0`
export. Providers that only implement `value-plugin` keep working. Run `ardent update` in a project with an older
bundled datetime package to install its commands.

Return one record per command from `describe-commands`. Give the local type name in `kind`, a command name unique within
the package, a title and the ordered list of arguments. Declare a `property-base` on the type. Ardent adds the qualified
command name to that prototype. For example, `datetime` declares `nextDate` on `DateTime` with no arguments. A writable
property that inherits a date can use the command to set a local value.

Give each argument a unique name and a type of `text`, `integer` or `boolean`. All arguments are required. The browser
prompts in declaration order. Direct callers supply the same values in that order. Ardent checks the count and types
before calling `run-command` with the local command name, local type name, current text and typed arguments. Integers
beyond the signed 64-bit range use the `unsigned` case. Return the proposed text for the selected property or an error.
Keep `provider.apply` pure for CEL callers.

Use the `interactive-plugin` world to call `prompt`, `show-result`, `confirm` and `review-edit`. Write sequential guest
code. Wasmtime suspends the call while the host waits. Only command invocations can use these imports. The packager
rejects calls to them during metadata inspection. Answering no to `confirm` resumes the guest with `false`. Declining an
edit review or pressing Esc cancels the invocation. Ardent checks the exact candidate after review and asks for review
itself if an interactive guest skips that step. Only a plain `y` approves a review. Confirmation of a message grants no
write access. Ardent validates the result and checks the selection, provider and permissions before saving through the
property editor.

The action's `call` is one registered operation, such as `setProperty(arguments)`. The host binds `arguments` to the
action signature. Nested effects and sequences are invalid. A successful operation may return no value.

Build the interactive test fixture separately from the release package. From the repository root run

```sh
cargo build --manifest-path guests/Cargo.toml --target-dir target/command-test --target wasm32-wasip2 \
  --release --locked -p ardent-datetime-component --features interactive-test
cp target/command-test/wasm32-wasip2/release/ardent_datetime_component.wasm \
  crates/ardent-format/tests/components/test-command.wasm
```

The fixed-default fixture supplies a leap day so host tests can check the value after reopening a project.

```sh
cargo build --manifest-path guests/Cargo.toml --target-dir target/default-test --target wasm32-wasip2 \
  --release --locked -p ardent-datetime-component --features fixed-default-test
cp target/default-test/wasm32-wasip2/release/ardent_datetime_component.wasm \
  crates/ardent-format/tests/components/test-default.wasm
```

## Selecting the scanner world

A scanner that generates bindings with `wit-bindgen` must select `format-plugin`. If your crate previously called
`wit_bindgen::generate!()`, keep the WIT file in its `wit/` directory and select the scanner world explicitly.

```rust
wit_bindgen::generate!({ world: "format-plugin" });
```

A query-based scanner can also export `query-setup` for separate query preparation. See
[`guests/rust/src/lib.rs`](rust/src/lib.rs) for an implementation using the shared guest bindings.

A plugin can also export the `syntax-highlighting` world alongside its scanner. The browser passes the open file's bytes
to `ardent:format/highlighter@0.1.0`. Return spans in source order with an inclusive start and exclusive end byte
offset, plus a category: keyword, string-literal, comment, heading or code. Each span must be nonempty, fit in the
source and end before or at the next span's start. Gaps appear as plain text. If the export is absent, the call fails or
any span is invalid, the browser displays plain source and keeps the outline available.

A plugin can export the `source-properties` world alongside its scanner. When the reader opens a document, Ardent passes
its source bytes to `ardent:format/node-properties@0.1.0`. Each returned group identifies a node by its zero-based index
in the scanner result, before Ardent adds the file root. Supply each node once and each property name once per node.
Return properties in display order. Set `inline` to true for each named value the outline should show. A missing export,
a failed call or an invalid result leaves the outline and source preview available.

## Format type tags

### Source creation

Export the optional `source-actions` world to implement creation. Its `grants` function pairs a local tag name with the
qualified type of a child it permits. On discovery, `signatures` receives the current source bytes and the selected
parent's zero-based scanner index, or `none` for the file root. Return the child types supported at that location and
the ordered argument names for each type. Each child type and each name within a signature can appear once.

Export `source-creation-drafts` to bind each named format input to an owner and a qualified property. Its `describe`
function receives the source, parent index, child type and input names for one signature. Return the owners in
parent-first order. Use `.` for the new child and a relative role for each descendant the format needs to describe. On
each owner, list the qualified properties the format supplies through a default, a source value or a derived label. Bind
the inputs in signature order. Each owner and property pair can have only one value. Bind a source text input to
`system.node.content` when the format exposes that property. The bundled components name this input `content`. Earlier
components can keep their existing input names and format-local text bindings.

For a Rust union, `name` initializes `system.root.name` on the union. The `field-name` and `declared-type` inputs
initialize `system.root.name` and `rust.field.declared-type` on the owner called `first-field`. The scanner supplies the
field's actual node path. For example, a reader who names the field `count` uses `--count/review.priority 3` to set its
stored priority. List properties that each instance needs in `required-properties`. Mark a format input required when
the source needs it, such as the name of a braced field. A tuple field supplies its own name.

The host intersects each offer with the parent’s grants. Preview asks only for missing inputs that the format requires.
The host then calls `prepare` with the source, parent, child type and bound format values in signature order. Validate
the inputs and return an insertion offset and bytes, or an error. The host scans the result, verifies the format’s
bindings and resolves explicit stored assignments on the actual nodes. Only the host can publish a verified insertion.

If callers can skip an input before supplying a later one, export `source-creation-slots` alongside `source-actions`.
Ardent calls `creation-slots.prepare` whenever you export it. It passes one slot per input in signature order. An
omitted input arrives as `none`, and an explicit empty string arrives as `some("")`. With only `source-actions`, Ardent
can omit trailing inputs. It reports an error if skipping an earlier input would shift a supplied value to another
property.

Use `source-creation-arguments` to supply contextual descriptions and value constraints for the ordered inputs. Its
`describe` function receives the same source and scanner index, child type and input name. The reported value type must
match the property declaration. A missing or invalid binding disables that child choice and supplies its rejection
reason. Other valid signatures from the same parent remain available. The host recognizes earlier packaged Rust and
Markdown signatures when each input maps to an existing property. A scanner can omit all creation exports.

The optional `property-actions` world adds a constraint for a create argument and source-backed property edits. In
`grants`, name a local type and a property it declares to grant edits by default. Given the owning declaration's scanner
index, `edits` names the type that declares the property, its name, its accepted value and its source range. Derived
node types can inherit the property and its grant. A zero-width range marks an insertion point. On submission `prepare`
receives the same declaration, property and value and returns the bounded replacement. Return the requested value.
Append one space when needed to separate the value from the next token. For a missing Rust return type, prefix the value
with ` -> `. The host checks the resulting property and surrounding outline before publication.

For files with many editable declarations, export the optional `editable-properties` world. Its `discover(source)`
function returns each editable node’s zero-based scanner index and the qualified property keys supported on that node.
The browser checks those keys against effective grants before marking a row editable. Saving performs the usual
per-target discovery and revision checks.

### Subtree deletion

Export the optional `source-deletion` world to support the inherited `delete-node` action. Its `removal` function
receives the current source and a zero-based scanner index. Return the complete removal extent, or `none` for an
unsupported node. Start from the full scan range, including annotations and section content. Extend it only over
adjacent line padding and a required list separator. A nested section can share its final line ending with its enclosing
list or quote. Preserve that whole LF or CRLF and any continuation prefix of the next block so the surviving lines
retain their original markers and indentation. When a final list item includes blank lines before the next block, leave
those lines in place. The host checks these boundaries and rescans the candidate to verify that the parent and all
unrelated nodes survive. Existing scanner components can omit this export.

### Sibling placement

Export the optional `source-placement` world to offer `move-node`. Its `payloads` function receives source bytes, an
ordered interval of sibling scanner indices, and the original and requested positions within that interval. Return one
nonempty byte range per sibling, in the original order. Each range contains the source that travels with that node.

Leave separators and unrelated source between the ranges. If the move crosses only separators, omit `separator` to keep
each gap in its slot. If the move crosses unrelated source, return the ordered byte ranges of the separator to use at
the destination. Take these bytes from the gap between the moved node and its next sibling for a forward move, or its
previous sibling for a backward move. The host keeps the rest of that gap at the removal site and moves other gaps with
their stationary siblings. It checks each range against the source, then rescans the result to verify node order, kinds
and parentage. Return `none` for an unsupported placement.

For faster action discovery, a plugin may also export `source-placement-discovery`. Its `independent` function receives
the complete group of sibling indices. Return `true` only if every sibling can move before or after every other sibling
without changing the outline's nodes or their parentage. Return `false` to let the host check individual placements. The
host verifies the selected move before it writes the source.

In Markdown, a heading moves with its whole section. Lists and checkbox items move with their nested blocks. The plugin
also supports outlined paragraphs, fences, indented code blocks, quotes and pipe tables, including blocks of different
kinds under the same parent. A move keeps front matter at the start of the file and preserves the parentage of every
block.

### Tag declarations and values

Export the optional `source-tags` world to declare typed properties and refine a node's base. Ardent qualifies local
names with the package’s `namespace`, using its name as the default. A scanner reporting `item` in the `markdown`
namespace supplies the default base `markdown.item`. The host supplies `markdown.file` on the file root. Generic kinds
need no explicit declaration.

Format and view plugins can declare rules in the manifest's `tags` mapping. Use a local tag name and the same ordered
lists as project tags. Ardent qualifies the owner with the namespace. Use a built-in verb or a fully qualified action ID
for each key in `preconditions`. A precondition restricts an existing grant. It cannot grant an action.

```yaml
namespace: demo
tags:
  file:
    invariants:
      - {name: nonempty, formula: 'children.size() > 0', message: Keep a child}
    preconditions:
      delete-node:
        - {name: ready, formula: 'false', message: Keep this file}
```

A view can put the same fields beside `applies-to` and `properties` on its tag. For example, an invariant on `demo.task`
can guard an optional deadline with `!has(entity.properties.deadline)`. The host evaluates the pure Boolean formula with
the effective values on each receiver. Only preconditions can read the action's typed `arguments` and the host's `today`
and `now`. Project extensions may add checks. To change a rule from a package, update that package.

Ardent reserves the `system` namespace for its built-in tags. To migrate an existing component, change its `#node` and
`#tag` markers to `#system.node` and `#system.tag`. Update the owners and qualified keys of built-in fields in source
values, edit declarations, and creation bindings, then rebuild the component.

Each declaration supplies a local name, its `tags` and its member definitions. In `tags`, list the local names of other
format tags that contribute properties, children or actions. Include the literal `#system.node` for a structural type or
`#system.tag` for a mixin in the WIT `declaration.tags` list. The host uses this marker to set the base and removes it
from the additional tags. Without a marker the host uses `#system.node`, including for declarations from existing
components. The file tag also has base `#system.node`. Rust gives `fn` the tag `vis-item`, a `#system.tag` mixin that
declares `visibility` and grants `set-property visibility`. Each member has a local name, a value type and an inline
display preference. Return per-node groups from `values` for the supplied source bytes. Each group identifies its
zero-based scanner node, the local tag and its individual field values. Identify each field by its declaring tag and
local name, even when the group inherits it. Each field value must match the declared type. For example, Markdown
refines a list item to `checkbox` and supplies the boolean value of `checkbox.checked`.

To supply the optional String `system.node.content`, emit a text field with owner `system.node` and name `content`. Use
the qualified key `system.node.content` in creation bindings and property edit declarations. A format can still declare
a local tag named `node` with its own `content` member. That member belongs to the format namespace. View plugins
receive the short property name `content`. The host also supplies the old short name `text` on bundled types that
previously declared it.

List tags and members in display order. Ardent visits contributing tags in order, displays each shared contributor once,
then displays the tag’s own members in declaration order. The optional `source-tag-descriptions` world adds help text to
the property browser. Each entry names a local tag and supplies its description. Set the optional `member` to a local
member name to describe that property. Each tag or member can have one description.

Export `source-tag-layouts` to publish required direct child names. Each `layouts` entry names a tag from your
`source-tags` declarations or the host-supplied `file` tag and lists its required children. A node of that type,
including a type derived from it, must supply each name once in its scanner result. A declared name has a named node
path even when its part is empty. The host exposes one extension permission, `final`. In the version 0.1 layout
interface, set both `allow-custom-children` and `allow-custom-properties` to true to permit project declarations. If
either is false or the layout is absent, the tag is final. Project tags can still supply their own children and
properties on the node.

Export `source-tag-child-types` to identify a named child's type before the host scans a file. Each entry supplies the
local parent tag, child name and local child tag. For example, Rust maps the `generic-params` child of `fn` to the
`generic-params` tag. The property viewer can then show the child type's default for `show-when-empty`. The scanner must
give that child the declared type or a type derived from it. Without a scoped override, the catalog uses the declared
child type’s default (`system.node` for an untyped slot). An individual node uses its concrete type’s default.

Use `show-when-empty` to supply a type's default visibility for empty nodes. A type can also supply an `empty-spelling`
such as `()` for an empty parameter list. Whitespace between delimiters still counts as empty. Comments, parameters and
statements count as content. The browser uses these declarations when it displays the outline. All nodes retain their
scanner indices and ranges.

The host checks references, inheritance, types and indices before accepting a result. The browser, stored views and CEL
receive a text projection of each typed value. Two source declarations with the same local name have distinct qualified
names in that projection. Older hosts can still call `source-properties` if the package exports both worlds.

Every format type inherits `set-property name` as its default primary edit from `system.root`. For a node with a written
name, expose `system.root.name` through `source-property-edits` and return the exact range of the name in the
declaration. Leave the edit out of discovery for a node with a fixed or generated label. Ardent uses the name edit in
the outline and property editor. For example, Rust can change the name in `fn observe` while keeping the function body
and its references intact.

A format can export `source-content-edits` to describe how to edit `system.node.content`. Return the scanner index,
source range, initial text and editor mode for each supported instance. Use the same range in `source-property-edits`
and its existing `prepare` operation. Rust bodies supply the text between their braces. YAML scalars supply decoded
text. After preparing a replacement, the host rescans the candidate and checks the requested value and the surrounding
source.

Export `source-property-unsets` when a source property can be removed. Its `discover` function returns the scan node
index, qualified property key, half-open byte range to delete and the editable value's byte range within it. Use
`syntax` to declare the literal prefix and suffix permitted around each property's value. Ardent checks those literals
during discovery, ignoring surrounding ASCII whitespace, and verifies the value range against the edit grant before
writing. Rust declares the arrow as the prefix for a function return type. Omit an offer where the syntax requires the
value, such as a Rust struct field's type.

Export `primary-property-edits` to make the outline edit key open a source property. Each declaration pairs a local tag
with the qualified property it owns or inherits. The normal property grant, per-node offer and revision checks still
apply. For example, Rust pairs `receiver` with `rust.receiver.receiver-form`.

Export `boolean-property-markers` for a Boolean represented in source by one keyword. Identify the local owner, its
Boolean property and the token that spells true. For example, Rust maps `parameter.binding-mutable` to `mut`. On a
simple binding, report `true` when the marker is present and `false` when it is absent. Prepare the change at the
keyword or its insertion point. The host checks the token, its optional separating space and the resulting Boolean.

## Host limits for format plugins

A scanner receives source bytes and the WASI 0.2 clock, random and environment functions it needs for deterministic
execution. Clocks report the epoch or zero, and random values are repeatable. Each call can request up to 64 KiB of
random bytes. The scanner sees empty arguments and environment variables. Calls that require files, sockets or blocking
I/O trap.

The host accepts manifests up to 1 MiB and components up to 64 MiB. A scan accepts at most 64 MiB of source. If a source
exceeds that limit, sync keeps its last good structure and continues with the next file. The host reports the cause of
each trap, escapes control characters in scanner diagnostics and limits the diagnostic text to 1,024 UTF-8 bytes.

The host gives instantiation and each call 5 billion units of Wasmtime fuel. The packaged parsers export the optional
`ardent:format/query-preparation@0.1.0` interface. The host calls its `prepare` function once before the first scan in
each instance. Query compilation gets its own fuel budget, so every file gets the full scan budget.

The host allows up to four linear memories of 64 MiB each and limits data returned across the component interface to 64
MiB per transfer. The host accepts up to 256 nested outline nodes and a conservative 64 MiB total for their expanded
node paths, including the file path, escaped labels and duplicate suffixes. Each file also has a fingerprint budget of
268,435,456 byte operations. Each byte in a node costs one operation plus one per label range. When a scan exceeds a
limit, sync reports the file and keeps its last good structure. After an execution trap, the next file gets a fresh
instance and budget.

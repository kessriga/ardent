# ardent-eval API reference

[Crate README](../README.md) · [Crate exports](../src/lib.rs) · [Ardent Object Model](../../../AOM.md)

Import the main types from `ardent_eval`. The public modules `inherited`, `requirements` and `predicates` contain the
checks listed below. A *slot* is a `(usize, usize)` pair of node index and property row. Slots belong to one revision.
Use the current node path and qualified key for a unique property. Keep the entry ID for repeated entries.

## Environment and programs

[Environment and Rules](../src/lib.rs) · [Formula evaluation](../src/inherited.rs)

| API | Meaning |
| --- | --- |
| `Environment::definitions` | The host's `TagDefinitions`. This is the one required method. `TagDefinitions` also implements `Environment`. |
| `reference_targets`, `formats`, `values`, `compilation_dir` | Optional host inputs. The defaults supply empty targets and plugins and no compilation directory. |
| `ReferenceTargets` | Map from node path to `ReferenceTarget`, with a type tag and ordered assignments. |
| `ReferenceTarget::accepts` | Check a required target tag against the target's base and tags. An unrestricted target passes. |
| `needs_reference_targets` | Examine declarations and view entries to decide whether to prepare project targets for evaluation. |
| `Rules::default()` | Start with empty provider inputs and no compiled programs. |
| `Rules::from_environment(env)` | Initialize value plugins, reference targets and the compilation directory. The caller still supplies definitions for each revision. |
| `set_values`, `set_cache_dir` | Update the value plugins or compilation directory. The evaluator discards affected compiled programs. |
| `Rules::draft` | Unanswered writable fields for the next file or catalog evaluation. |
| `resolve(file, receiver, restore)` | Evaluate one bound file in place. `restore` selects an optional slot for strict restore checks. Returns `Result<(), String>`. |
| `resolve_tags(defs)` | Evaluate tag formulas and return `TagResults`. Use `defs.resolve_tag_property` to read a result. |
| `inherited::tag_results(defs, env)` | Evaluate a catalog with a fresh `Rules` instance. |

## File inputs

[Source and stored inputs](../src/source_inputs.rs) · [Child defaults](../src/defaults.rs) · [Binding guide](inputs.md)

| API | Meaning |
| --- | --- |
| `SourceInputs::from(rows)` | Convert a format plugin's `SourceRows` into properties, declaration IDs and members. |
| `include_source` | Add the written range and eligible fallback content for one node. |
| `for_view`, `legacy_text` | Supply rows to a view plugin, including the former `text` name where supported. |
| `StoredInputs::entries` | Map from node index to view name to a vector of validated field maps. |
| `StoredInputs::errors` | Failures by view name. `ProviderErrors` holds a file error and errors keyed by node index. |
| `StoredInputs::error(views, nodes)` | First relevant error for a half-open node range. Supply sorted view names or `None` for all views. |
| `predicates::ReceiverInputs` | Source facts, source error, stored entries, optional format functions and receiver indexes for one file. |
| `Defaults::resolve(defs, outline, tags)` | Match named child defaults and visibility to actual nodes. An invalid assignment index returns `AssignmentError`. |
| `child_default`, `value`, `show_when_empty` | Read a typed `ChildDefault` with its owner, the display text, or the effective visibility setting. |

## ResolvedFile

[File methods](../src/file.rs) · [ResolvedProperty and Origin](../../ardent-core/src/tags/resolution.rs)

| Operation | Result or effect |
| --- | --- |
| `new(outline, definitions, tags)` | Take ownership of one outline, its catalog and assignments by node index. |
| `bind(slot, id, local, supplied)` | Bind a declaration or entry ID. `local` is `Option<Option<FieldValue>>`. `supplied` is `Option<&str>`. |
| `receiver_index(path)` | Node index or a missing receiver error. |
| `key(slot)` | Qualified declaration key, following the entry ID in `view_declarations` when present. |
| `at(slot)` | A borrowed `ResolvedProperty` for that occurrence, if bound. |
| `property_slot(node, key)`, `property(node, key)` | The unique slot or its property. No match gives `Ok(None)`. Multiple matches give an ambiguity error. |
| `origin(slot)` | Declaring owner, first direct route and sources of the current result. |
| `text(slot)` | Display text when available. Use `effective` to distinguish absence from failure. |
| `required_keys(node)` | Keys required through the base and ordered tags after resolution. The view entry carries its own additional requirements. |
| `check_required(node, key)` | Check one result strictly. Returns `Result<(), RequiredValueError>`. |

`file.expressions` records evaluated expressions by slot. `file.provider_fields` holds parsed plugin fields by value
type and text. `file.checked_references` flags calculations that can depend on project reference targets.

## Requirements and drafts

[Declaration checks](../src/inherited.rs) · [Draft checks](../src/requirements.rs) · [Validation guide](validation.md)

| API | Meaning |
| --- | --- |
| `inherited::validate_requirements` | Run a catalog check with a fresh `RequirementValidator`. |
| `inherited::RequirementValidator::catalog` | Validate rule declarations and required dependencies for the catalog. |
| `RequirementValidator::check` | Check a base, ordered tags and optional view entry. Return dependency depth by declaration. |
| `requirements::InputOrder` | Collect depths with `validate` and order a map of pending inputs with `ordered`. |
| `requirements::calculated_input`, `has_required_calculations` | Identify a custom formula on a property or calculated requirements in the project. |
| `requirements::DraftInputs::include`, `DraftInputs::creation` | Register one pending field or construct the set from draft owner paths and pending fields. |
| `requirements::required_calculations` | Collect node path and property pairs to check for a newly scanned subtree. |
| `ResolvedFile::needs_input` | Return whether a writable field still needs an answer, or explain why the result failed. |
| `ResolvedFile::creation_inputs` | Return the first group of pending fields ready for answers after checking independent branches. |
| `requirements::check_tag` | Check a proposed tag and retain outstanding questions in the supplied vector. |

## Predicates

[Predicate API](../src/predicates.rs) · [CLI validation](../../ardent-cli/src/sync/validation.rs)

All names in this table belong to `ardent_eval::predicates`.

| API | Meaning |
| --- | --- |
| `validate_declarations` | Check declared rule expressions, types and allowed inputs. |
| `Failures` | Map from receiver and rule or requirement ID to a comparison value and a message. |
| `validate_change(before, after, edited)` | Reject a new or changed failure, or any remaining failure on the edited receiver. |
| `tag_failures`, `validate_catalog` | Collect tag failures or compare proposed catalog failures with the current environment. |
| `ActionContext` | The `ReceiverInputs` and `Rules` used for action checks. |
| `Invocation`, `Phase` | Action ID and arguments, checked during `Discovery` or `Execution`. |
| `check`, `check_at` | Check preconditions with the host clock or a supplied `ZonedDateTime`. |
| `move_checks` | Check shared move preconditions once and return a callable for each direction and target. |
| `edit_actions`, `check_tag_edit` | Identify action IDs for a property edit or check preconditions for a tag edit. |
| `check_property_rename` | Reject a rename when rule reads or argument checks may change. |

## Diagnose a missing value

Read the outer lookup result before inspecting the property. `file.property(node, key)?` can yield no binding. For a
bound property, `effective` distinguishes `Ok(Some(value))`, `Ok(None)` and `Err(error)`. Calling `required()` also
rejects successful absence, empty text and empty lists.

| [RequiredValueError](../../ardent-core/src/tags/requirements.rs) | What to inspect |
| --- | --- |
| `Missing` | The effective value is absent or empty when required. Check the formula result and any explicit clear. |
| `MissingInput` | The calculation needs an absent property input. For a draft, check `needs_input`. |
| `MissingNodeInput` | A formula on a tag reached a fact available only on a node. |
| `InvalidStored` | A stored value failed provider validation. Inspect the provider's reason. |
| `Invalid` | Inspect the reason for an invalid binding, ambiguous lookup, cycle or evaluation failure. |

`file.requirement_errors` records errors by slot. `file.invariant_failures` records failed invariants by node path and
rule ID. `file.diagnostics` contains messages for display. Keep the structured results when comparing revisions.

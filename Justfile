default:
    @just --list

# Format the Rust workspace.
fmt:
    cargo fmt --all

fmt-check:
    cargo fmt --all --check

# Format the specified Markdown files.
[positional-arguments]
fmt-md +files:
    rumdl fmt --no-cache --enable MD013 --exclude "crates/ardent-format/tests/markdown/**" "$@"

lint:
    cargo clippy --locked --workspace --all-targets -- -D warnings

test:
    cargo test --locked --workspace

build:
    cargo build --locked --workspace

test-recipes:
    python3 scripts/test_recipes.py

# Run the fast checks after each fix.
check-fast: fmt-check
    cargo test --locked -p ardent-core -p ardent-tui --lib
    cargo test --locked -p ardent-format --lib -- runtime::value:: runtime::rename_shorthands::tests:: scanner_namespace_qualifies_fallback_types_and_changes_the_revision published_namespace_preserves_existing_guest_edit_and_creation_bindings packages_sharing_a_protocol_command_keep_distinct_grants
    cargo test --locked -p ardent-cli --test init -- fresh_init_starts_unchecked_and_uses_selected_user_packages split_arrow_sequences repeat_init_preserves_a_format_shadowed repeat_init_rechecks_packages
    cargo test --locked -p ardent-cli --test plugin -- refresh_bundled_ sync_recovers_ project_refresh_checks_ update_refreshes_a_view_package two_releases_refresh_the_same_user
    cargo test --locked -p ardent-cli --test browse -- deadline rust_lsp_ single_file_ cycles_and_edits_settings picker_creates_and_edits_a_rust_field_and_markdown_checkbox markdown_checklist_progress_ edit_the_review_priority_on_the_tagged_example_checkbox numbers_list_items_within_each_list_and_previews_the_selection edits_range_fields_and_inspects_the_source_span edits_a_yaml_scalar_from_the_outline_and_property_inspector edits_a_parameter_and_body_contents_in_the_outline
    cargo test --locked -p ardent-cli --bin ardent -- publication_holds_the_project_lock picker::tests:: plugin::dependencies:: sync::views::edit::tests::first_stored_edit browse::single::tests:: sync::startup::tests:: source_insertion::replacement::tests:: source_insertion::windows_metadata::tests:: project_tags:: tag_lifecycle:: agent::tags:: agent::conversation_tests:: agent::codex::tests:: agent::plan::tests:: sync::actions::lsp:: sync::actions::lsp_session:: sync::actions::workspace::tests:: sync::actions::workspace_publish:: sync::actions::workspace_receipt::tests:: browse::tag_catalog::tests:: browse::commands::tests:: browse::properties::tests:: browse::tests:: sync::tag_definitions::tests:: sync::views::source_inputs::tests:: reorder::property::tests:: definition_edit::rename_yaml::tests:: target_tag_requires_a_reference_and_a_known_tag list_reference_occurrences_keep_order_duplicates_and_literal_string_lists cancellation_and_external_edits_preserve_the_configuration browse::computed:: browse::computed_tests:: browse::settings::tests:: browse::source_edits::tests::
    cargo test --locked -p ardent-cli --test sync fast::
    cargo test --locked -p ardent-format --test rust -- semantic_rename_ intrinsic_edits_use_the_granted_range_on_the_written_node
    python3 -B -m unittest scripts.test_recipes.RecipeTests.test_install_refreshes_only_the_bundles_at_cargos_destination

# Run the full workspace and recipe checks after the last fix.
check: fmt-check lint test build test-recipes

# Install the release binary and its bundled plugins.
[positional-arguments]
install root="":
    sh scripts/install.sh --checkout "$1"

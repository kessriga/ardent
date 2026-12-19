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
    cargo test --locked -p ardent-model
    cargo run --locked -p ardent-model --example ticket
    cargo test --locked -p ardent-rust-move -p ardent-rust-project --lib
    cargo test --locked -p ardent-execution --lib
    cargo test --locked -p ardent-core -p ardent-source -p ardent-tui --lib
    cargo test --locked -p ardent-format --lib -- stored_view_integers_must_cross_the_guest_boundary_exactly shared_scanner_waiters only_verified_identical_bytes unchanged_view_package_waits_for_its_first_call interrupted_scanner cold_and_warm_query a_session_reuses bounds_execution runtime::value:: runtime::rename_shorthands::tests:: scanner_namespace_qualifies_fallback_types_and_changes_the_revision published_namespace_preserves_existing_guest_edit_and_creation_bindings packages_sharing_a_protocol_command_keep_distinct_grants move_engine_is_mandatory
    cargo test --locked -p ardent-cli --test init -- fresh_init_starts_unchecked_and_uses_selected_user_packages split_arrow_sequences repeat_init_preserves_a_format_shadowed repeat_init_rechecks_packages refuses_to_overwrite_a_changed_configuration repeat_init_refuses_a_replaced_project
    cargo test --locked -p ardent-cli --test plugin -- refresh_bundled_ sync_recovers_ project_refresh_checks_ update_refreshes_a_view_package two_releases_refresh_the_same_user
    cargo test --locked -p ardent-cli --test browse -- outline_shortcuts_move_an_expanded_module typing_a_question_while_opening message_bar_ creates_a_named_source_child_from_an_inline_draft picker_preserves_multiline_markdown_and_project_strings_until_confirmation packaged_agent_conversation edit_a_project_tag_reference_with_the_dropdown edits_a_child_default_in_the_rust_tag_catalog browser_can_quit_while_initial_sync terminal_disconnect interruption_restores quit_during_refresh restoring_read_permission switches_global_themes deadline rust_lsp_ single_file_ cycles_and_edits_settings picker_creates_and_edits_a_rust_field_and_markdown_checkbox markdown_checklist_progress_ edit_the_review_priority_on_the_tagged_example_checkbox numbers_list_items_within_each_list_and_previews_the_selection edits_range_fields_and_inspects_the_source_span edits_a_yaml_scalar_from_the_outline_and_property_inspector edits_a_parameter_and_body_contents_in_the_outline
    cargo test --locked -p ardent-cli --bin ardent -- execution::tests:: view_verification_hashes agent::codex::transport:: publication_holds_the_project_lock picker::tests:: plugin::dependencies:: sync::definition_edit::child_default::tests:: sync::definition_edit::declaration::tests::edits_typed_defaults sync::views::creation_store::receipt::tests:: sync::views::files::tests:: sync::views::edit::tests::editing_local_metadata sync::views::tags::tests:: sync::views::edit::tests::provider_defaults sync::views::edit::tests::editing_rechecks_the_selected_row sync::views::edit::tests::a_pending_move sync::views::edit::tests::first_stored_edit browse::single::tests:: sync::startup::tests:: source_insertion::replacement::tests:: source_insertion::windows_metadata::tests:: project_tags:: tag_lifecycle:: agent::tags:: agent::conversation_tests:: agent::codex::tests:: agent::plan::tests:: sync::actions::lsp:: sync::actions::lsp_session:: sync::actions::move_worker:: sync::actions::workspace::tests:: sync::actions::workspace_publish:: sync::actions::workspace_receipt::tests:: browse::watch::tests:: browse::tag_catalog::tests:: browse::commands::tests:: browse::properties::tests:: browse::tests:: sync::tag_definitions::tests:: sync::views::source_inputs::tests:: reorder::property::tests:: reorder::tests:: definition_edit::rename_yaml::tests:: target_tag_requires_a_reference_and_a_known_tag list_reference_occurrences_keep_order_duplicates_and_literal_string_lists cancellation_and_external_edits_preserve_the_configuration browse::computed:: browse::computed_tests:: browse::settings::tests:: browse::source_edits::tests::
    cargo test --locked -p ardent-cli --test sync fast::
    cargo test --locked -p ardent-format --test rust -- semantic_rename_ semantic_move_ intrinsic_edits_use_the_granted_range_on_the_written_node
    python3 -B -m unittest scripts.test_recipes.RecipeTests.test_install_refreshes_only_the_bundles_at_cargos_destination

# Run the full workspace and recipe checks after the last fix.
check: fmt-check lint test build test-recipes

# Install the release binary and its bundled plugins.
[positional-arguments]
install root="":
    sh scripts/install.sh --checkout "$1"

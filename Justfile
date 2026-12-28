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

test-computed:
    cargo test --locked --manifest-path guests/Cargo.toml --target-dir target/guests -p ardent-computed-component --lib

# Run the fast checks after each fix.
check-fast: fmt-check test-computed
    cargo test --locked -p ardent-model
    cargo run --locked -p ardent-model --example ticket
    cargo test --locked -p ardent-cli -p ardent-actions -p ardent-core -p ardent-eval -p ardent-source -p ardent-tui -p ardent-execution -p ardent-rust-move -p ardent-rust-project --lib
    cargo test --locked -p ardent-cli -p ardent-actions --doc
    cargo test --locked -p ardent-cli -p ardent-format --lib -- stored_view_integers_must_cross_the_guest_boundary_exactly shared_scanner_waiters only_verified_identical_bytes unchanged_view_package_waits_for_its_first_call interrupted_scanner cold_and_warm_query a_session_reuses bounds_execution runtime::actions:: runtime::computed:: runtime::value:: runtime::rename_shorthands::tests:: scanner_namespace_qualifies_fallback_types_and_changes_the_revision published_namespace_preserves_existing_guest_edit_and_creation_bindings packages_sharing_a_protocol_command_keep_distinct_grants move_engine_is_mandatory
    cargo test --locked -p ardent-cli -p ardent-format --test rust -- semantic_rename_ semantic_move_ intrinsic_edits_use_the_granted_range_on_the_written_node \
        create_in_the_selected_inherent_impl a_created_field_exposes_its_writable_declared_type
    cargo test --locked -p ardent-cli --bin ardent -- --skip ::live_rust_ \
        execution::tests:: view_verification_hashes publication_holds_the_project_lock picker::tests:: plugin::dependencies:: \
        sync::definition_edit::child_default::tests:: sync::definition_edit::declaration::tests::edits_typed_defaults \
        sync::views::creation_store:: sync::views::files:: sync::views::tags::tests:: \
        sync::views::rename::tests::rename sync::views::rename::tests::project_rename sync::views::rename::tests::local_rename \
        sync::views::rename::tests::deletion_removes_only_the_declaring_tags_qualified_uses \
        sync::views::edit::tests::provider_defaults sync::views::edit::tests::a_pending_move first_stored_edit_is_rejected \
        first_stored_edit_retry_refuses first_stored_edit_retries_only first_stored_edit_validates_then_creates \
        editing_rechecks_the_selected_row_and_ editing_rechecks_the_selected_row_before_changing_ \
        editing_rechecks_the_selected_row_before_renaming_a_rule_input editing_rechecks_the_selected_row_before_saving_a_tag_assignment \
        editing_rechecks_the_selected_row_provider_ editing_rechecks_the_selected_row_when_a_required_value \
        editing_rechecks_the_selected_row_protects_a_child editing_rechecks_the_selected_row_preserves_a_formula \
        adding_a_requirement_preserves_a_date saving_an_empty_required_string \
        required_reference_list_repair_checks_the_whole_draft project_tags::tests:: \
        sync::startup::tests:: source_insertion::replacement::tests:: source_insertion::windows_metadata::tests:: \
        tag_lifecycle:: agent::tags:: agent::conversation_tests:: agent::codex::tests:: agent::codex::transport:: \
        agent::plan::tests::discovery_checks_whole_argument_maps agent::plan::tests::rule_rejection_stops_a_projected_step agent::plan::tests::chained_properties_can_repair \
        agent::plan::tests::review_rejects_ agent::plan::tests::approved_plan_rejects_ \
        agent::plan::tests::source_free_children_list_their_grants agent::plan::tests::a_union_preview agent::plan::tests::previews_the_properties_of agent::plan::tests::review_and_apply_a_complete \
        agent::plan::tests::heading:: initialization::complex_rust_initializers initialization::a_named_field \
        initialization::named_creation_preview_and_ initialization::named_creation_preview_checks_live_owners \
        initialization::named_creation_preview_rechecks_only_references initialization::named_creation_preview_rechecks_the_clock \
        initialization::named_creation_preview_discards_the_reorder initialization::dependent_creation_previews initialization::impossible_domain \
        initialization::a_generated_attribute initialization::rust_field_creation initialization::required_reference_targets \
        initialization::listing_actions_and_child_types initialization::plan_advances_its_own_cross_file_positions \
        sync::views::identity::tests:: agent::plan::tests::an_agent_can_chain_its_own_identical_moves \
        relocation::consecutive_moves_share_projected_notes_and_config \
        relocation::moving_an_assignment relocation::moving_a_subtree relocation::invariants_on_rewritten \
        relocation::a_rewritten_default relocation::moving_an_invalid_heading relocation::moving_a_child_reports_both_affected_parents \
        relocation::discovery_checks_each_sibling_and_destination_before_offering_moves \
        workspace::simultaneous_approvals workspace::recovery_reports_conflicting_caller workspace::rename_reports_calculated_links workspace::workspace_rename_can_break_an_invariant \
        sync::actions::lsp:: sync::actions::lsp_session:: sync::actions::move_worker:: sync::actions::workspace::tests:: \
        sync::actions::workspace_publish:: sync::actions::workspace_receipt::tests:: \
        browse::single::tests:: browse::watch::tests:: browse::tag_catalog::tests:: browse::commands::tests:: \
        browse::properties::tests:: browse::tests:: browse::computed_tests:: browse::settings::tests:: browse::source_edits::tests:: \
        sync::tag_definitions::tests:: reorder::property::tests:: reorder::tests:: reconcile::publication::tests:: definition_edit::rename_yaml::tests:: \
        target_tag_requires_a_reference_and_a_known_tag list_reference_occurrences_keep_order_duplicates_and_literal_string_lists \
        cancellation_and_external_edits_preserve_the_configuration
    cargo test --locked -p ardent-cli --test sync -- fast:: --skip yaml_installs_at_both_scopes_and_refreshes_an_enabled_project
    cargo test --locked -p ardent-cli --test init -- fresh_init_starts_unchecked_and_uses_selected_user_packages split_arrow_sequences repeat_init_preserves_a_format_shadowed repeat_init_rechecks_packages refuses_to_overwrite_a_changed_configuration repeat_init_refuses_a_replaced_project
    cargo test --locked -p ardent-cli --test plugin -- refresh_bundled_ sync_recovers_ update_refreshes_a_view_package two_releases_refresh_the_same_user
    cargo test --locked -p ardent-cli --test browse -- outline_shortcuts_move_an_expanded_module typing_a_question_while_opening message_bar_ creates_a_named_source_child_from_an_inline_draft picker_preserves_multiline_markdown_without_asking_for_a_domain_value packaged_agent_conversation edit_a_project_tag_reference_with_the_dropdown edits_a_child_default_in_the_rust_tag_catalog browser_can_quit_while_initial_sync terminal_disconnect interruption_restores quit_during_refresh restoring_read_permission switches_global_themes deadline rust_lsp_ --skip rust_lsp_rename_across_files --skip rust_lsp_renames_the_example_observe_method single_file_ cycles_and_edits_settings picker_creates_and_edits_a_rust_field_and_markdown_checkbox markdown_checklist_progress_ edit_the_review_priority_on_the_tagged_example_checkbox numbers_list_items_within_each_list_and_previews_the_selection edits_range_fields_and_inspects_the_source_span edits_a_yaml_scalar_from_the_outline_and_property_inspector edits_a_parameter_and_body_contents_in_the_outline
    python3 -B -m unittest scripts.test_recipes.RecipeTests.test_install_refreshes_only_the_bundles_at_cargos_destination

# Run the full workspace and recipe checks after the last fix.
check: fmt-check lint test build test-recipes test-computed

# Install the release binary and its bundled plugins.
[positional-arguments]
install root="":
    sh scripts/install.sh --checkout "$1"

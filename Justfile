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
    cargo test --locked -p ardent-cli --test browse -- single_file_ numbers_list_items_within_each_list_and_previews_the_selection edits_a_yaml_scalar_from_the_outline_and_property_inspector edits_a_parameter_and_body_contents_in_the_outline 
    cargo test --locked -p ardent-cli --bin ardent -- browse::single::tests:: source_insertion::replacement::tests:: source_insertion::windows_metadata::tests:: project_tags:: tag_lifecycle:: agent::tags:: agent::conversation_tests:: agent::codex::tests:: agent::plan::tests::review_and_apply_a_complete_function_implementation agent::plan::tests::reviewed_rust_body_uses_the_enclosing_layout_and_preserves_literals browse::computed::tests::source_lookups_charge_only_the_properties_the_formula_reads browse::tag_catalog::tests:: sync::views::source_inputs::tests:: reorder::property::tests:: definition_edit::rename_yaml::tests:: browse::computed:: browse::computed_tests::tag_labels:: browse::computed_tests::yaml_example:: browse::computed_tests::documented_heading_progress browse::settings::tests::  browse::source_edits::tests::
    cargo test --locked -p ardent-cli --test sync fast::
    cargo test --locked -p ardent-format --test rust intrinsic_edits_use_the_granted_range_on_the_written_node
    python3 -B -m unittest scripts.test_recipes.RecipeTests.test_install_refreshes_only_the_bundles_at_cargos_destination

# Run the full workspace and recipe checks after the last fix.
check: fmt-check lint test build test-recipes

# Install the release binary and its bundled plugins.
[positional-arguments]
install root="":
    sh scripts/install.sh --checkout "$1"

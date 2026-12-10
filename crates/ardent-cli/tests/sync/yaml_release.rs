use std::fs;
use std::path::Path;

use ardent_core::structure::Structure;

use crate::common::{ardent_command, create_project, snapshot, temp_dir};
use crate::{Run, TestResult};

#[test]
fn yaml_installs_at_both_scopes_and_refreshes_an_enabled_project() -> TestResult {
    let home = temp_dir()?;
    let project = temp_dir()?;
    let root = project.path();
    create_project(root, &[])?;
    let command = |args: &[&str]| -> TestResult {
        let output = ardent_command(env!("CARGO_BIN_EXE_ardent"))
            .env("XDG_CONFIG_HOME", home.path())
            .current_dir(root)
            .args(args)
            .output()?;
        Run(output).assert_success();
        Ok(())
    };
    let config = root.join(".ardent/config.yaml");
    let empty_config = fs::read(&config)?;
    let release = snapshot(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../plugins/yaml"))?;
    let user_package = home.path().join("ardent/plugins/yaml");
    let project_package = root.join(".ardent/plugins/yaml");
    command(&["plugin", "install", "yaml"])?;
    assert_eq!(snapshot(&user_package)?, release);
    assert_eq!(fs::read(&config)?, empty_config);
    for file in ["settings.yaml", "settings.yml"] {
        fs::write(root.join(file), "server: api\n")?;
    }
    fs::write(&config, "schema: 1\nformats: {yaml: {}}\n")?;
    command(&["sync"])?;
    for file in ["settings.yaml", "settings.yml"] {
        let record = root
            .join(".ardent/cache/files")
            .join(file)
            .join("structure.yaml");
        let structure = Structure::from_yaml(&fs::read_to_string(record)?)?;
        assert_eq!(structure.outline.nodes[1].path, format!("{file}#server"));
    }
    command(&["plugin", "install", "yaml", "--project"])?;
    assert_eq!(snapshot(&project_package)?, release);
    fs::write(project_package.join("format.wasm"), "outdated component")?;
    let enabled_config = fs::read(&config)?;
    command(&["update"])?;
    assert_eq!(snapshot(&project_package)?, release);
    assert_eq!(fs::read(&config)?, enabled_config);
    command(&["plugin", "remove", "yaml"])?;
    command(&["sync"])?;
    Ok(())
}

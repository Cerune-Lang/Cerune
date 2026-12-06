use cerune_lang::{modules, project};
use std::path::Path;

/// Examples that import another project need their declared application and read grant.
pub fn load(path: &Path) -> modules::Compilation {
    let project = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/project_dependencies");
    let result = if path == project.join("src/main.ceru") {
        let manifest = project.join("Cerune.toml");
        project::read_targets(&manifest)
            .and_then(|targets| targets.load_application(&manifest, &project, "report"))
    } else {
        modules::load(path).map_err(|e| e.render())
    };
    result.unwrap_or_else(|e| panic!("{}: {e}", path.display()))
}

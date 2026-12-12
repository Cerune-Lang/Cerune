use cerune_lang::{modules, project};
use std::path::Path;

/// Run the route comparisons with the same registered source graph as the CLI.
pub fn load(path: &Path) -> modules::Compilation {
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples");
    for directory in path
        .ancestors()
        .skip(1)
        .take_while(|d| d.starts_with(&examples))
    {
        let mut project_root = false;
        for manifest in ["Cerune.toml", "Cerune.locked.toml"].map(|name| directory.join(name)) {
            if !manifest.is_file() {
                continue;
            }
            project_root = true;
            let targets = project::read_targets(&manifest).expect("valid example manifest");
            if let Some((name, _)) = targets
                .targets
                .iter()
                .find(|(_, target)| directory.join(&target.entry) == path)
            {
                return targets
                    .load_target(&manifest, directory, name)
                    .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            }
        }
        if project_root {
            break;
        }
    }
    modules::load(path).unwrap_or_else(|e| panic!("{}: {}", path.display(), e.render()))
}

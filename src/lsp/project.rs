//! A project session is scoped by the CLI. Client URIs only identify revisions.
use super::{Document, publish};
use cerune_lang::{
    project::{self, TargetList},
    source::{SourceId, SourceKind, Span},
};
use serde_json::Value;
use std::{
    collections::BTreeMap,
    path::{Path, PathBuf},
};
use url::Url;

pub(super) struct Project {
    manifest: PathBuf,
    directory: PathBuf,
    target: String,
    list: TargetList,
    last_error: Option<String>,
}

pub(super) fn start(args: &[String]) -> Result<(), String> {
    const USAGE: &str =
        "usage: cerune project lsp <name> --manifest <path> --allow-read <project-directory>";
    let [name, flag, manifest, allow, grant] = args else {
        return Err(USAGE.into());
    };
    if flag != "--manifest" || allow != "--allow-read" || manifest.is_empty() || grant.is_empty() {
        return Err(USAGE.into());
    }
    let manifest = PathBuf::from(manifest);
    let directory = std::path::absolute(grant).map_err(|e| e.to_string())?;
    let list = project::read_targets(&manifest)?;
    if !list.targets.contains_key(name) {
        return Err(format!("unknown project target: {name}"));
    }
    list.check_read_grant(&manifest, &directory)?;
    super::serve(super::Server {
        project: Some(Project {
            manifest,
            directory,
            target: name.clone(),
            list,
            last_error: None,
        }),
        ..Default::default()
    })
}

impl Project {
    pub(super) fn let_style(&self) -> cerune_lang::format::LetStyle {
        self.list
            .syntax
            .unwrap_or_default()
            .let_prefix
            .format_style()
    }

    // Never canonicalize a client path on disk. The project loader chooses and
    // opens every imported source, even if a revision exists for the same name.
    pub(super) fn relative(&self, uri: &str) -> Option<PathBuf> {
        let url = Url::parse(uri).ok()?;
        if url.scheme() != "file"
            || url.host().is_some()
            || url.query().is_some()
            || url.fragment().is_some()
        {
            return None;
        }
        let path = url.to_file_path().ok()?;
        let relative = path.strip_prefix(&self.directory).ok()?;
        if relative.extension()? != "ceru"
            || !relative
                .components()
                .all(|c| matches!(c, std::path::Component::Normal(_)))
            || !self
                .list
                .roots
                .iter()
                .any(|root| root == "." || relative.starts_with(root))
            || self
                .list
                .dependencies
                .values()
                .any(|dep| !dep.path.is_empty() && relative.starts_with(&dep.path))
        {
            return None;
        }
        Some(relative.to_owned())
    }

    pub(super) fn refresh(
        &mut self,
        open: &BTreeMap<String, Document>,
        changed: &str,
        replies: &mut Vec<Value>,
    ) {
        let documents: BTreeMap<_, _> = open
            .iter()
            .filter_map(|(uri, doc)| {
                doc.path
                    .as_ref()
                    .map(|path| (path.as_path(), (uri.as_str(), doc)))
            })
            .collect();
        let mut updates = BTreeMap::new();
        if open.contains_key(changed) {
            updates.insert(changed, vec![]);
        }
        let previous = self.last_error.take();
        if let Some(uri) = previous.as_deref().filter(|u| open.contains_key(*u)) {
            updates.insert(uri, vec![]);
        }
        if let Some((uri, diag)) = self.diagnose(&documents) {
            self.last_error = Some(uri.to_owned());
            updates.insert(uri, vec![diag]);
        }
        for (uri, diagnostics) in updates {
            replies.push(publish(uri, Some(open[uri].version), diagnostics));
        }
    }

    fn diagnose<'a>(
        &self,
        documents: &BTreeMap<&Path, (&'a str, &Document)>,
    ) -> Option<(&'a str, Value)> {
        let entry = Path::new(&self.list.targets[&self.target].entry);
        let &(fallback, doc) = documents.get(entry).or_else(|| documents.values().next())?;
        let revisions = documents
            .iter()
            .map(|(p, (_, d))| (p.to_path_buf(), d.text.as_str()))
            .collect();
        let (sources, diagnostic) = match self.list.diagnose_target(
            &self.manifest,
            &self.directory,
            &self.target,
            &revisions,
        ) {
            Ok(report) => report,
            Err(message) => return Some((fallback, doc.at(Span::empty(0), &message))),
        };
        let d = diagnostic?;
        let mut message = d.message().to_owned();
        if let Some(span) = d.primary_span()
            && let Some(file) = if span.source_id() == SourceId::ANONYMOUS {
                sources.files().next()
            } else {
                sources.get(span.source_id())
            }
        {
            if matches!(file.kind(), SourceKind::User)
                && let Some(&(uri, current)) = documents.get(Path::new(file.name()))
                && file.text() == current.text
            {
                return Some((uri, current.at(span, &message)));
            }
            // Attribute a saved or bundled file by name, never by reusing its
            // offsets as a range in an unrelated open document.
            message = format!("{} (byte {}): {message}", file.name(), span.start());
        }
        Some((fallback, doc.at(Span::empty(0), &message)))
    }
}

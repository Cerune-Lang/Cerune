//! Check every runnable example once, including those compiled with project settings.
use std::path::Path;

#[path = "example_compilation.rs"]
mod example_compilation;

pub fn compare_all(label: &str, check: fn(&Path, &cerune_lang::ir::Program)) {
    fn files(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                files(&p, out);
            } else if p.extension().is_some_and(|e| e == "ceru") {
                out.push(p);
            }
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut all = vec![];
    files(&root.join("examples"), &mut all);
    all.sort();
    let sources = root.join("examples/source_files");
    all.retain(|file| file.parent() != Some(sources.as_path()));

    // Take one path at a time so the long animation examples can run together.
    let workers = std::thread::available_parallelism().map_or(1, |n| n.get().min(4));
    let pending = std::sync::Mutex::new(all.iter());
    let first_failure = std::sync::Mutex::new(None);
    std::thread::scope(|scope| {
        for _ in 0..workers {
            scope.spawn(|| {
                loop {
                    let Some(file) = pending.lock().unwrap().next() else {
                        break;
                    };
                    let example = file.strip_prefix(root).unwrap().display();
                    eprintln!("{label} comparison: {example}");
                    let started = std::time::Instant::now();
                    let result = std::panic::catch_unwind(|| {
                        check(file, &example_compilation::load(file).to_ir().unwrap());
                    });
                    if let Err(error) = result {
                        eprintln!("{label} failed: {example} {:?}", started.elapsed());
                        first_failure.lock().unwrap().get_or_insert(error);
                    } else {
                        eprintln!("{label} elapsed: {example} {:?}", started.elapsed());
                    }
                }
            });
        }
    });
    // Finish checking the other examples, then propagate the original panic.
    if let Some(error) = first_failure.into_inner().unwrap() {
        std::panic::resume_unwind(error);
    }
    let count = all.len();
    eprintln!("compared {count} runnable examples");
    assert!(count >= 115, "coverage: {count}");
}

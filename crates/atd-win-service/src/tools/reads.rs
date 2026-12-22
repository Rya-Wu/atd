//! Execute a bounded set of already authorized reads. Keep path verification
//! and the approved preview for each item, even when sharing an open file.
use super::{confirm, execute, files, pages, preview, read_preview, target, workspace_read};
use serde_json::Value;
use std::{collections::BTreeMap, path::Path};

// Bound parallel workers while allowing arbitrarily many queued requests.
pub(crate) const CONCURRENCY: usize = 20;

type Output = Result<String, String>;

#[derive(Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Read {
    pub name: String,
    pub args: Value,
}

impl Read {
    fn group(&self, index: usize) -> (&str, Option<&str>, Option<usize>) {
        let path = self.args.get("path").and_then(Value::as_str);
        let shared = match self.name.as_str() {
            "read_file" => self.args.get("start_line").is_some(),
            "find_files" | "grep" => true,
            _ => false,
        };
        (&self.name, path, (!shared).then_some(index))
    }
}

pub(crate) fn parallel(
    dir: &Path,
    root: Option<&Path>,
    task: u64,
    reads: &[Read],
    project: bool,
) -> Vec<Output> {
    let mut groups = BTreeMap::new();
    for (i, read) in reads.iter().enumerate() {
        groups.entry(read.group(i)).or_insert_with(Vec::new).push(i);
    }
    std::thread::scope(|scope| {
        let jobs: Vec<_> = groups
            .values()
            .map(|indices| {
                scope.spawn(move || {
                    let mut pending = Vec::new();
                    let mut results = Vec::new();
                    for &i in indices {
                        let r = &reads[i];
                        match preview(dir, root, &r.name, &r.args, task) {
                            Ok(label) => pending.push((i, label)),
                            Err(e) => results.push((i, Err(e))),
                        }
                    }
                    if let [(i, label)] = &pending[..] {
                        let r = &reads[*i];
                        let output = if project
                            && matches!(r.name.as_str(), "read_file" | "find_files" | "grep")
                        {
                            root.ok_or_else(|| "Select a workspace".to_owned())
                                .and_then(|root| {
                                    workspace_read(dir, root, &r.name, &r.args, label, task)
                                })
                        } else {
                            execute(dir, root, &r.name, &r.args, label, task, &mut |_| Ok(()))
                        };
                        results.push((*i, output));
                    } else if !pending.is_empty() {
                        let outputs = shared(dir, root, reads, &pending);
                        match outputs {
                            Ok(values) => {
                                for ((i, _), value) in pending.into_iter().zip(values) {
                                    let outcome = if project {
                                        value
                                    } else {
                                        value.and_then(|v| pages::spill(dir, task, v))
                                    };
                                    results.push((i, outcome));
                                }
                            }
                            Err(e) => results
                                .extend(pending.into_iter().map(|(i, _)| (i, Err(e.clone())))),
                        }
                    }
                    results
                })
            })
            .collect();
        let mut outputs = vec![Err("读取线程意外中止".into()); reads.len()];
        for job in jobs {
            if let Ok(results) = job.join() {
                for (i, result) in results {
                    outputs[i] = result;
                }
            }
        }
        outputs
    })
}

fn shared(
    dir: &Path,
    root: Option<&Path>,
    reads: &[Read],
    pending: &[(usize, String)],
) -> Result<Vec<Output>, String> {
    let root = root.ok_or("Select a workspace")?;
    let first = &reads[pending[0].0];
    let requests = pending
        .iter()
        .map(|(i, label)| (&reads[*i].args, label.as_str()))
        .collect::<Vec<_>>();
    match first.name.as_str() {
        "find_files" | "grep" => {
            let results = files::search(dir, root, &first.name, &requests)?;
            Ok(results.into_iter().map(Ok).collect())
        }
        "read_file" => {
            let local = target(root, super::arg(&first.args, "path")?, dir)?;
            let file = local.open()?;
            let mut ranges = Vec::new();
            for (args, label) in requests {
                confirm(label, &read_preview(&local.path, &file, args)?)?;
                ranges.push(files::ranges(args)?.ok_or("Missing range")?);
            }
            files::excerpts(file, &ranges)
        }
        _ => Err("Unexpected shared read".into()),
    }
}

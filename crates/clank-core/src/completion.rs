use std::collections::{BTreeSet, HashSet};
use std::sync::{Arc, RwLock};

use clank_manifest::ManifestRegistry;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionRequest {
    pub line: String,
    pub cursor: usize,
    pub tab_count: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CompletionKind {
    Command,
    Subcommand,
    Flag,
    PathExecutable,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionCandidate {
    pub value: String,
    pub kind: CompletionKind,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CompletionResult {
    pub replace_range: (usize, usize),
    pub candidates: Vec<CompletionCandidate>,
    pub preserve_input: bool,
}

#[derive(Clone)]
pub struct CompletionEngine {
    registry: Arc<RwLock<ManifestRegistry>>,
    path_exec_override: Option<Vec<String>>,
}

impl Default for CompletionEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl CompletionEngine {
    pub fn new() -> Self {
        let registry = clank_manifest::try_registry()
            .unwrap_or_else(|| Arc::new(RwLock::new(ManifestRegistry::new())));
        Self {
            registry,
            path_exec_override: None,
        }
    }

    pub fn with_registry(registry: Arc<RwLock<ManifestRegistry>>) -> Self {
        Self {
            registry,
            path_exec_override: None,
        }
    }

    pub fn with_path_executables(mut self, path_execs: Vec<String>) -> Self {
        self.path_exec_override = Some(path_execs);
        self
    }

    pub fn complete(&self, request: &CompletionRequest) -> CompletionResult {
        let cursor = request.cursor.min(request.line.len());
        let line = &request.line[..cursor];
        let (replace_start, replace_end, token_prefix) = token_under_cursor(line, cursor);
        let tokens = split_tokens(line);

        let listing_mode = request.tab_count >= 2;

        let mut manifest_candidates = Vec::new();
        let mut path_candidates = Vec::new();

        {
            let reg = self.registry.read().unwrap_or_else(|p| p.into_inner());
            if tokens.is_empty() || (tokens.len() == 1 && replace_start == 0) {
                manifest_candidates.extend(
                    reg.names()
                        .map(|name| CompletionCandidate {
                            value: name.to_string(),
                            kind: CompletionKind::Command,
                        })
                        .collect::<Vec<_>>(),
                );
            } else {
                let command = tokens[0];
                if let Some(manifest) = reg.get(command) {
                    if token_prefix.starts_with('-') {
                        manifest_candidates.extend(
                            extract_flags(&manifest.help_text).into_iter().map(|flag| {
                                CompletionCandidate {
                                    value: flag,
                                    kind: CompletionKind::Flag,
                                }
                            }),
                        );
                    } else {
                        manifest_candidates.extend(manifest.subcommands.iter().map(|sub| {
                            CompletionCandidate {
                                value: sub.name.clone(),
                                kind: CompletionKind::Subcommand,
                            }
                        }));

                        if tokens.len() >= 2
                            && let Some(sub) = reg.get_subcommand(command, tokens[1])
                        {
                            manifest_candidates.extend(
                                extract_flags(&sub.help_text).into_iter().map(|flag| {
                                    CompletionCandidate {
                                        value: flag,
                                        kind: CompletionKind::Flag,
                                    }
                                }),
                            );
                        }
                    }
                }
            }
        }

        if tokens.is_empty() || (tokens.len() == 1 && replace_start == 0) {
            let path_execs = if let Some(override_execs) = &self.path_exec_override {
                override_execs.clone()
            } else {
                discover_path_executables()
            };
            path_candidates.extend(path_execs.into_iter().map(|name| CompletionCandidate {
                value: name,
                kind: CompletionKind::PathExecutable,
            }));
        }

        let manifest_filtered = filter_and_sort_candidates(manifest_candidates, &token_prefix);
        let path_filtered = filter_and_sort_candidates(path_candidates, &token_prefix);

        let mut dedup = HashSet::new();
        let mut merged = Vec::new();
        for candidate in manifest_filtered.into_iter().chain(path_filtered) {
            if dedup.insert(candidate.value.clone()) {
                merged.push(candidate);
            }
        }

        let preserve_input = if merged.is_empty() {
            false
        } else if listing_mode {
            true
        } else {
            merged.len() > 1
        };

        CompletionResult {
            replace_range: (replace_start, replace_end),
            candidates: merged,
            preserve_input,
        }
    }
}

fn split_tokens(line: &str) -> Vec<&str> {
    line.split_whitespace().collect()
}

fn token_under_cursor(line: &str, cursor: usize) -> (usize, usize, String) {
    let bytes = line.as_bytes();
    let mut start = cursor;
    while start > 0 && !bytes[start - 1].is_ascii_whitespace() {
        start -= 1;
    }

    let mut end = cursor;
    while end < line.len() && !bytes[end].is_ascii_whitespace() {
        end += 1;
    }

    (start, end, line[start..cursor].to_string())
}

fn filter_and_sort_candidates(
    candidates: Vec<CompletionCandidate>,
    prefix: &str,
) -> Vec<CompletionCandidate> {
    let mut exact = Vec::new();
    let mut starts = Vec::new();
    let mut broad = Vec::new();

    for c in candidates {
        if prefix.is_empty() {
            starts.push(c);
            continue;
        }

        if c.value == prefix {
            exact.push(c);
        } else if c.value.starts_with(prefix) {
            starts.push(c);
        } else if c.value.contains(prefix) {
            broad.push(c);
        }
    }

    exact.sort_by(|a, b| a.value.cmp(&b.value));
    starts.sort_by(|a, b| a.value.cmp(&b.value));
    broad.sort_by(|a, b| a.value.cmp(&b.value));

    exact.into_iter().chain(starts).chain(broad).collect()
}

fn extract_flags(help_text: &str) -> Vec<String> {
    let mut flags = BTreeSet::new();
    for token in help_text.split_whitespace() {
        if token.starts_with("--") {
            let cleaned = token
                .trim_end_matches(',')
                .trim_end_matches(';')
                .trim_end_matches(':')
                .to_string();
            if cleaned.len() > 2 {
                flags.insert(cleaned);
            }
        }
    }
    flags.into_iter().collect()
}

fn discover_path_executables() -> Vec<String> {
    #[cfg(target_family = "wasm")]
    {
        Vec::new()
    }

    #[cfg(not(target_family = "wasm"))]
    {
        use std::os::unix::fs::PermissionsExt;

        let mut names = BTreeSet::new();
        let mut search_dirs: BTreeSet<String> = std::env::var("PATH")
            .unwrap_or_default()
            .split(':')
            .filter(|d| !d.is_empty())
            .map(str::to_string)
            .collect();

        let grease_bin = std::env::var("CLANK_GREASE_BIN_DIR")
            .unwrap_or_else(|_| "/usr/lib/prompts/bin".to_string());
        search_dirs.insert(grease_bin);

        for dir in search_dirs {
            let Ok(entries) = std::fs::read_dir(dir) else {
                continue;
            };
            for entry in entries.flatten() {
                let Ok(meta) = entry.metadata() else {
                    continue;
                };
                if !meta.is_file() {
                    continue;
                }
                if meta.permissions().mode() & 0o111 == 0 {
                    continue;
                }
                if let Some(name) = entry.file_name().to_str() {
                    names.insert(name.to_string());
                }
            }
        }
        names.into_iter().collect()
    }
}

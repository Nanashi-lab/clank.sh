use clank_core::completion::{CompletionEngine, CompletionKind, CompletionRequest};
use clank_manifest::{CommandManifest, ManifestRegistry};
use std::sync::{Arc, RwLock};

fn test_engine(path_execs: Vec<&str>) -> CompletionEngine {
    let mut registry = ManifestRegistry::new();

    let mut ask = CommandManifest::builder("ask", "AI ask command");
    ask.help_text = "Usage: ask --model --json --fresh".to_string();

    let mut context = CommandManifest::builder("context", "Context operations");
    let mut show = CommandManifest::builder("show", "Show context");
    show.help_text = "Usage: context show --verbose".to_string();
    context.subcommands.push(show);

    registry.register(ask);
    registry.register(context);
    registry.register(CommandManifest::builder("clone", "Clone things"));
    registry.register(CommandManifest::builder("clank", "Meta command"));

    let registry = Arc::new(RwLock::new(registry));
    CompletionEngine::with_registry(registry)
        .with_path_executables(path_execs.into_iter().map(str::to_string).collect())
}

#[test]
fn manifest_first_then_path_merge() {
    let engine = test_engine(vec!["ask", "alpha-tool", "zeta-script"]);
    let req = CompletionRequest {
        line: "a".to_string(),
        cursor: 1,
        tab_count: 2,
    };

    let result = engine.complete(&req);
    assert_eq!(result.replace_range, (0, 1));
    let values: Vec<_> = result
        .candidates
        .iter()
        .map(|c| (c.value.clone(), c.kind.clone()))
        .collect();
    assert_eq!(
        values,
        vec![
            ("ask".to_string(), CompletionKind::Command),
            ("clank".to_string(), CompletionKind::Command),
            ("alpha-tool".to_string(), CompletionKind::PathExecutable),
            ("zeta-script".to_string(), CompletionKind::PathExecutable),
        ]
    );
}

#[test]
fn second_tab_lists_candidates_preserving_input() {
    let engine = test_engine(vec![]);
    let req_first = CompletionRequest {
        line: "cl".to_string(),
        cursor: 2,
        tab_count: 1,
    };
    let first = engine.complete(&req_first);
    assert!(first.preserve_input, "first tab preserves ambiguous input");
    assert_eq!(
        first
            .candidates
            .iter()
            .map(|c| c.value.as_str())
            .collect::<Vec<_>>(),
        vec!["clank", "clone"]
    );

    let req_second = CompletionRequest {
        line: "cl".to_string(),
        cursor: 2,
        tab_count: 2,
    };
    let second = engine.complete(&req_second);
    assert!(
        second.preserve_input,
        "second tab listing mode still preserves input"
    );
    assert_eq!(second.replace_range, (0, 2));
}

#[test]
fn subcommand_and_flag_completion() {
    let engine = test_engine(vec![]);

    let sub_req = CompletionRequest {
        line: "context sh".to_string(),
        cursor: 10,
        tab_count: 2,
    };
    let sub = engine.complete(&sub_req);
    assert_eq!(sub.replace_range, (8, 10));
    assert_eq!(
        sub.candidates
            .iter()
            .map(|c| (c.value.as_str(), &c.kind))
            .collect::<Vec<_>>(),
        vec![("show", &CompletionKind::Subcommand)]
    );

    let flag_req = CompletionRequest {
        line: "ask --".to_string(),
        cursor: 6,
        tab_count: 2,
    };
    let flags = engine.complete(&flag_req);
    assert_eq!(flags.replace_range, (4, 6));
    assert_eq!(
        flags
            .candidates
            .iter()
            .map(|c| c.value.as_str())
            .collect::<Vec<_>>(),
        vec!["--fresh", "--json", "--model"]
    );
}

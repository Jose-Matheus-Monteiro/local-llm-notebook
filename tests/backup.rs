#![cfg(target_os = "linux")]

use serde_json::Value;
use std::fs;
use std::path::Path;
use std::process::Command;

fn invoke(data: &Path, args: &[&str]) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_local-llm-notebook"))
        .env("XDG_DATA_HOME", data)
        .args(args)
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn restore_copies_sources_only_when_they_are_in_the_backup() {
    let root = tempfile::tempdir().unwrap();
    let original = root.path().join("ref.txt");
    let content = "the accessible refund manual";
    fs::write(&original, content).unwrap();
    invoke(root.path(), &["ingest", original.to_str().unwrap()]);
    for include in [false, true] {
        let basename = if include { "full.zip" } else { "index.zip" };
        let archive = root.path().join(basename);
        let mut backup_args = vec!["backup", archive.to_str().unwrap()];
        if include {
            backup_args.push("--include-files");
        }
        invoke(root.path(), &backup_args);
        let name = if include { "Cópias" } else { "Trechos" };
        let mut restore_args = vec!["restore", archive.to_str().unwrap(), "--name", name];
        if include {
            restore_args.extend(["--files-dir", root.path().to_str().unwrap()]);
        }
        invoke(root.path(), &restore_args);
        let hits = invoke(
            root.path(),
            &["search", "refund", "--json", "--notebook", name],
        );
        let response: Value = serde_json::from_str(&hits).unwrap();
        let source = response["results"][0]["path"].as_str().unwrap();
        assert_eq!(response["results"][0]["text"], content);
        if include {
            assert_ne!(source, original.to_str().unwrap());
            assert_eq!(fs::read_to_string(source).unwrap(), content);
        } else {
            assert_eq!(source, format!("backup:{}", original.display()));
        }
    }
    assert_eq!(fs::read_to_string(original).unwrap(), content);
}

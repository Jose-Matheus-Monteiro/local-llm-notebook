use serde_json::Value;
use std::fs;
use std::path::Path;
use std::process::{Command, Output};

fn run(db: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_local-llm-notebook"))
        .arg("--db")
        .arg(db)
        .args(args)
        .output()
        .unwrap()
}

fn search(db: &Path, query: &str) -> Value {
    let output = run(db, &["search", query, "--json"]);
    assert!(output.status.success(), "{:?}", output);
    serde_json::from_slice::<Value>(&output.stdout).unwrap()["results"].clone()
}

#[test]
fn opens_an_existing_python_index() {
    let folder = tempfile::tempdir().unwrap();
    let db = folder.path().join("index.sqlite3");
    let previous = rusqlite::Connection::open(&db).unwrap();
    previous.execute_batch(
        "CREATE VIRTUAL TABLE chunks USING fts5(
           text, filename, path UNINDEXED, page UNINDEXED,
           line_start UNINDEXED, line_end UNINDEXED,
           tokenize='unicode61 remove_diacritics 2'
         );
         INSERT INTO chunks VALUES ('Prazo de reembolso', 'manual.pdf', '/docs/manual.pdf', 2, 1, 1);",
    ).unwrap();
    drop(previous);
    let sources = search(&db, "reembolso");
    assert_eq!(sources[0]["page"], 2);
    assert_eq!(sources[0]["path"], "/docs/manual.pdf");
    assert_eq!(sources[0]["citation"], "/docs/manual.pdf · Página 2");
}

#[test]
fn registered_folder_skips_unchanged_files_and_filters_current_metadata() {
    let root = tempfile::tempdir().unwrap();
    let db = root.path().join("index.sqlite3");
    let folder = root.path().join("docs");
    fs::create_dir(&folder).unwrap();
    let text = folder.join("manual.txt");
    let markdown = folder.join("policy.md");
    fs::write(&text, "refund procedure").unwrap();
    fs::write(&markdown, "refund policy").unwrap();
    let added = run(&db, &["folder", "add", folder.to_str().unwrap()]);
    assert!(added.status.success(), "{added:?}");
    let first = run(&db, &["folder", "sync"]);
    assert!(first.status.success(), "{first:?}");
    let second = run(&db, &["folder", "sync"]);
    assert!(second.status.success(), "{second:?}");
    assert!(String::from_utf8_lossy(&second.stdout).contains("2 sem alterações"));

    let filtered = run(
        &db,
        &[
            "search",
            "refund",
            "--format",
            "md",
            "--after",
            "1970-01-01",
            "--limit",
            "1",
            "--json",
        ],
    );
    assert!(filtered.status.success(), "{filtered:?}");
    let results: Value = serde_json::from_slice(&filtered.stdout).unwrap();
    assert_eq!(results["results"][0]["path"], markdown.to_str().unwrap());
    fs::remove_file(&markdown).unwrap();
    let third = run(&db, &["folder", "sync"]);
    assert!(third.status.success(), "{third:?}");
    assert!(String::from_utf8_lossy(&third.stdout).contains("1 removido"));
    assert_eq!(search(&db, "refund").as_array().unwrap().len(), 1);
}

#[test]
fn reindex_only_replaces_chunks_after_successful_extraction() {
    let folder = tempfile::tempdir().unwrap();
    let db = folder.path().join("index.sqlite3");
    let path = folder.path().join("manual.md");
    let ingest = || run(&db, &["ingest", path.to_str().unwrap()]);

    fs::write(&path, "\nPolítica\r\nA aprovação ocorre em 15 dias.\n").unwrap();
    assert!(ingest().status.success());
    let original = search(&db, "aprovacao");
    assert_eq!(original[0]["line_start"], 2);
    assert_eq!(original[0]["line_end"], 3);

    fs::write(&path, "").unwrap();
    assert!(!ingest().status.success());
    assert_eq!(search(&db, "aprovacao"), original);

    fs::write(&path, "A renovação ocorre em 30 dias.").unwrap();
    assert!(ingest().status.success());
    assert_eq!(search(&db, "aprovacao"), serde_json::json!([]));
    assert_eq!(
        search(&db, "renovacao")[0]["text"],
        "A renovação ocorre em 30 dias."
    );
}

#[test]
fn reindex_synchronizes_one_folder_including_when_it_becomes_empty() {
    let workspace = tempfile::tempdir().unwrap();
    let db = workspace.path().join("index.sqlite3");
    let folder = workspace.path().join("documentos locais");
    let nested = folder.join("subpasta");
    let sibling = workspace.path().join("documentos locais vizinhos");
    fs::create_dir_all(&nested).unwrap();
    fs::create_dir(&sibling).unwrap();

    let updated = nested.join("manual.md");
    let deleted = folder.join("anexo.txt");
    let outside = sibling.join("referencia.txt");
    let added = nested.join("guia.txt");
    fs::write(&updated, "embasamento").unwrap();
    fs::write(&deleted, "comprovante").unwrap();
    fs::write(&outside, "referência").unwrap();
    assert!(
        run(
            &db,
            &[
                "ingest",
                folder.to_str().unwrap(),
                sibling.to_str().unwrap()
            ]
        )
        .status
        .success()
    );

    fs::write(&updated, "aprovação").unwrap();
    fs::write(&added, "resolução").unwrap();
    fs::remove_file(&deleted).unwrap();
    fs::remove_file(&outside).unwrap();
    let reindex = || run(&db, &["ingest", folder.to_str().unwrap()]);
    assert!(reindex().status.success());
    assert_eq!(search(&db, "embasamento"), serde_json::json!([]));
    assert_eq!(search(&db, "comprovante"), serde_json::json!([]));
    assert_eq!(search(&db, "aprovacao")[0]["text"], "aprovação");
    assert_eq!(search(&db, "resolucao")[0]["text"], "resolução");
    assert_eq!(search(&db, "referencia")[0]["text"], "referência");

    fs::remove_dir_all(&nested).unwrap();
    let empty = reindex();
    assert!(empty.status.success());
    assert!(
        String::from_utf8(empty.stdout)
            .unwrap()
            .contains("2 removido(s)")
    );
    assert_eq!(search(&db, "aprovacao resolucao"), serde_json::json!([]));
}

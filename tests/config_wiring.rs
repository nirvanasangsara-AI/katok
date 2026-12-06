use assert_cmd::Command;
use predicates::prelude::*;

#[test]
fn cli_honors_configured_chunk_gap_when_syncing() {
    let dir = tempfile::tempdir().expect("create tempdir");
    let config = dir.path().join("katok.toml");
    std::fs::write(&config, "chunk_gap_group_seconds = 9999\n").expect("write config");
    let data_dir = dir.path().join("data");

    Command::cargo_bin("katok")
        .expect("katok binary")
        .args([
            "--config",
            config.to_str().expect("utf8 config"),
            "--data-dir",
            data_dir.to_str().expect("utf8 data"),
            "sync",
            "--source",
            "fixture",
            fixture("group_gap.jsonl").to_str().expect("utf8 fixture"),
            "--json",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"chunks\": 1"));
}

#[test]
fn cli_honors_configured_semantic_dir_when_indexing() {
    let dir = tempfile::tempdir().expect("create tempdir");
    let config = dir.path().join("katok.toml");
    std::fs::write(&config, "semantic_dir = \"custom-semantic\"\n").expect("write config");
    let data_dir = dir.path().join("data");

    Command::cargo_bin("katok")
        .expect("katok binary")
        .args([
            "--config",
            config.to_str().expect("utf8 config"),
            "--data-dir",
            data_dir.to_str().expect("utf8 data"),
            "sync",
            "--source",
            "fixture",
            fixture("replies.jsonl").to_str().expect("utf8 fixture"),
            "--json",
        ])
        .assert()
        .success();

    Command::cargo_bin("katok")
        .expect("katok binary")
        .env("KATOK_EMBEDDER", "mock")
        .args([
            "--config",
            config.to_str().expect("utf8 config"),
            "--data-dir",
            data_dir.to_str().expect("utf8 data"),
            "index",
            "--json",
        ])
        .assert()
        .success();

    let document_dir = data_dir.join("custom-semantic/source/chunks");
    let documents = std::fs::read_dir(document_dir)
        .expect("read semantic docs")
        .collect::<Result<Vec<_>, _>>()
        .expect("collect semantic docs");
    assert_eq!(documents.len(), 1);
    assert!(documents[0]
        .file_name()
        .to_str()
        .expect("utf8 filename")
        .starts_with("window_"));
}

#[test]
fn cli_honors_configured_snippet_length_when_searching() {
    let dir = tempfile::tempdir().expect("create tempdir");
    let config = dir.path().join("katok.toml");
    std::fs::write(&config, "snippet_length = 5\n").expect("write config");
    let data_dir = dir.path().join("data");

    Command::cargo_bin("katok")
        .expect("katok binary")
        .args([
            "--config",
            config.to_str().expect("utf8 config"),
            "--data-dir",
            data_dir.to_str().expect("utf8 data"),
            "sync",
            "--source",
            "fixture",
            fixture("group_gap.jsonl").to_str().expect("utf8 fixture"),
            "--json",
        ])
        .assert()
        .success();

    Command::cargo_bin("katok")
        .expect("katok binary")
        .args([
            "--config",
            config.to_str().expect("utf8 config"),
            "--data-dir",
            data_dir.to_str().expect("utf8 data"),
            "search",
            "keyword",
            "점검",
            "--json",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"snippet\": \"첫 번째 \""));
}

#[test]
fn cli_refuses_semantic_dir_outside_the_data_directory() {
    let dir = tempfile::tempdir().expect("create tempdir");
    let config = dir.path().join("katok.toml");
    let outside = dir.path().join("outside");
    std::fs::create_dir(&outside).expect("outside dir");
    std::fs::write(
        &config,
        format!("semantic_dir = \"{}\"\n", outside.display()),
    )
    .expect("write config");
    let data_dir = dir.path().join("data");

    Command::cargo_bin("katok")
        .expect("katok binary")
        .args([
            "--config",
            config.to_str().expect("utf8 config"),
            "--data-dir",
            data_dir.to_str().expect("utf8 data"),
            "doctor",
            "--json",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "semantic_dir must stay inside the data directory",
        ));

    let relative = dir.path().join("relative.toml");
    std::fs::write(&relative, "semantic_dir = \"../outside\"\n").expect("write relative");
    Command::cargo_bin("katok")
        .expect("katok binary")
        .args([
            "--config",
            relative.to_str().expect("utf8 config"),
            "--data-dir",
            data_dir.to_str().expect("utf8 data"),
            "doctor",
            "--json",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "semantic_dir must stay inside the data directory",
        ));
}

#[test]
fn cli_wipe_index_does_not_follow_an_in_tree_symlink() {
    use std::os::unix::fs::symlink;

    let dir = tempfile::tempdir().expect("create tempdir");
    let data_dir = dir.path().join("data");
    let exports = data_dir.join("exports");
    std::fs::create_dir_all(&exports).expect("exports");
    let marker = exports.join("transcript.md");
    std::fs::write(&marker, b"keep").expect("marker");
    symlink(&exports, data_dir.join("semantic")).expect("semantic symlink");

    Command::cargo_bin("katok")
        .expect("katok binary")
        .args([
            "--data-dir",
            data_dir.to_str().expect("utf8 data"),
            "wipe-index",
            "--yes",
            "--json",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains(
            "semantic_dir must stay inside the data directory",
        ));

    assert_eq!(std::fs::read(&marker).expect("marker survives"), b"keep");
    assert!(data_dir
        .join("semantic")
        .symlink_metadata()
        .expect("link metadata")
        .file_type()
        .is_symlink());
}

fn fixture(name: &str) -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/kakao")
        .join(name)
}

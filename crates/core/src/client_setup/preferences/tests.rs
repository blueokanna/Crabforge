use super::*;
use crate::backup_sync::Options;

fn transfer() -> Result<Transfer<'static>> {
    Transfer::new(&Options {
        url: "http://127.0.0.1:1/fixture/",
        user: "user",
        password: "password",
        passphrase: "fixture-key",
        revision: None,
    })
}

#[test]
fn missing_unreadable_and_ambiguous_settings_never_authorize_a_write() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().canonicalize()?;
    let file = root.join("pi.json");
    let tx = transfer()?;
    let targets = [(NativeAgent::Pi, file.clone())];
    let row = json!({"agent":"pi","keys":[{"path":["theme"],"value":"dark"}]});
    for data in [None, Some("{"), Some(r#"{"theme":"one","theme":"two"}"#)] {
        if let Some(data) = data {
            fs::write(&file, data)?;
        }
        let mut files = vec![row.clone()];
        let plan = stage(&root, &tx, &mut files, &root, &targets)?;
        assert!(plan.edits.is_empty() && plan.upload.is_empty());
        assert!(plan.skipped.contains("pi"));
        assert_eq!(files, vec![row.clone()]);
        assert_eq!(native_settings::read(&file)?.as_deref(), data);
    }
    fs::write(&file, r#"{"theme":"light"}"#)?;
    let mut unread = vec![json!({"agent":"pi","unread":true})];
    let plan = stage(&root, &tx, &mut unread, &root, &targets)?;
    assert!(plan.skipped.contains("pi") && plan.upload.is_empty() && plan.edits.is_empty());
    for mut rows in [
        vec![row.clone(), row],
        vec![json!({"agent":"pi","keys":[{"path":["theme"]},{"path":["theme"]}]})],
        vec![
            json!({"agent":"pi","keys":[{"path":["terminal"]},{"path":["terminal","showImages"]}]}),
        ],
        vec![
            json!({"agent":"pi","keys":[{"path":["terminal","showImages"]},{"path":["terminal"]}]}),
        ],
    ] {
        assert!(stage(&root, &tx, &mut rows, &root, &targets).is_err());
    }
    for overlap in [file, root.join("settings.json")] {
        let shared = [targets[0].clone(), (NativeAgent::Claude, overlap)];
        assert!(stage(&root, &tx, &mut Vec::new(), &root, &shared).is_err());
    }
    Ok(())
}

#[test]
fn rollback_preserves_the_previous_recovery_copy_and_external_edits() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().canonicalize()?;
    let claude = root.join("claude.json");
    let pi = root.join("pi.json");
    let targets = [
        (NativeAgent::Claude, claude.clone()),
        (NativeAgent::Pi, pi.clone()),
    ];
    let tx = transfer()?;
    let initial = r#"{"env":{"TOKEN":"private-fixture"}}"#;
    fs::write(&claude, initial)?;
    fs::write(&pi, "{}")?;
    let plan = |theme: &str| {
        let mut rows = ["claude", "pi"]
            .into_iter()
            .map(|agent| json!({"agent":agent, "keys":[{"path":["theme"],"value":theme}]}))
            .collect();
        stage(&root, &tx, &mut rows, &root, &targets)
    };
    commit(&root, &tx, &plan("dark")?)?;
    let saved = root.join("client-settings/claude.bin");
    let sealed = fs::read(&saved)?;
    let dark = fs::read_to_string(&claude)?;
    let next = plan("light")?;
    let manual = r#"{"theme":"custom"}"#;
    fs::write(&pi, manual)?;
    assert!(commit(&root, &tx, &next).is_err());
    assert_eq!(fs::read_to_string(&claude)?, dark);
    assert_eq!(fs::read_to_string(&pi)?, manual);
    let dir = saved.parent().unwrap();
    recovery(dir, "claude", &claude, &dark)?;
    assert_eq!(fs::read(&saved)?, sealed);
    // A crash after native replacement but before the backup rename is recoverable.
    let light = &next.edits[0].updated;
    fs::write(&claude, light)?;
    let (pending, saved) = recovery(dir, "claude", &claude, light)?;
    assert!(!pending.exists());
    let bytes = fs::read(saved)?;
    let key = protection("claude", &claude, light);
    assert_eq!(
        &**local_secret::transform(&root, &key, &bytes, false)?,
        dark.as_bytes()
    );
    assert!(
        local_secret::transform(&root, &protection("claude", &pi, light), &bytes, false).is_err()
    );
    Ok(())
}

#[test]
fn schedules_need_review_for_new_access_and_do_not_restore_removed_preferences() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path().canonicalize()?;
    let file = root.join("config.toml");
    let targets = [(NativeAgent::Codex, file.clone())];
    let mut tx = transfer()?;
    let original = "sandbox_mode = \"read-only\"\n[tui]\nanimations = true\n[features]\nweb_search_request = false\n";
    fs::write(&file, original)?;
    let mut rows = vec![];
    let first = stage(&root, &tx, &mut rows, &root, &targets)?;
    commit(&root, &tx, &first)?;
    fs::write(&file, original.replace("animations = true\n", ""))?;
    let mut rows = vec![json!({"agent":"codex","keys":[
        {"path":["sandbox_mode"],"value":"workspace-write"},
        {"path":["tui","animations"],"value":true},
        {"path":["features","web_search_request"],"value":true},
        {"path":["approval_policy"],"value":"never"}
    ]})];
    tx.active = Some(&|| true);
    let plan = stage(&root, &tx, &mut rows, &root, &targets)?;
    assert_eq!(plan.skipped.len(), 4);
    assert!(plan.edits.is_empty() && plan.upload.is_empty());
    tx.active = None;
    let review = stage(&root, &tx, &mut rows, &root, &targets)?;
    assert_eq!(
        review.download,
        ["codex.sandbox_mode", "codex.features.web_search_request"]
    );
    assert!(review.skipped.contains("codex.tui.animations"));
    assert!(review.skipped.contains("codex.approval_policy"));
    Ok(())
}

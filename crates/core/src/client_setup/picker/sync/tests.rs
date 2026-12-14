use super::*;
use crate::{backup_sync::Options, catalog};
use crabforge_test_support::server::{Incoming, IntoResponse, Router, StatusCode, any, serve};
use std::{
    fs,
    sync::{Arc, Mutex},
};
use tokio::net::TcpListener;

#[tokio::test]
async fn magpie_agents_preserve_foreign_fields_and_isolate_private_routes() -> Result<()> {
    const SECRET: &str = "backup-passphrase-fixture";
    let bytes = Arc::new(Mutex::new(Vec::new()));
    let dir = tempfile::tempdir()?;
    let race = Arc::new(Mutex::new(None::<String>));
    let app = Router::new().fallback(any({
        let bytes = bytes.clone();
        let race = race.clone();
        let root = dir.path().to_owned();
        move |Incoming { body, headers, .. }| {
            let bytes = bytes.clone();
            let race = race.clone();
            let root = root.clone();
            async move {
                let mut current = bytes.lock().unwrap();
                if body.is_empty() {
                    return ([("etag", r#""current""#)], current.clone()).into_response();
                }
                assert_eq!(
                    headers.get("if-match").unwrap().to_str().unwrap(),
                    r#""current""#
                );
                *current = body.to_vec();
                if let Some(edit) = race.lock().unwrap().take() {
                    let _lock = native_settings::lock(&root).unwrap();
                    fs::write(root.join("agy-gateway.json"), edit).unwrap();
                }
                StatusCode::OK.into_response()
            }
        }
    }));
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/shared.magpie-backup", listener.local_addr()?);
    let server = tokio::spawn(serve(listener, app));
    let exercise = move || -> Result<()> {
        let root = dir.path();
        let mut models = catalog::ModelCatalog::default();
        models.models.push("personal".into());
        catalog::sync_subscription_models(root, config::AccountSubscription::Codex, models)?;
        let mut cfg = config::load(root)?;
        cfg.listen = "127.0.0.1:3330".parse()?;
        for p in [
            json!({"id":"browser","web_site":"chatgpt","models":["chatgpt-web"]}),
            json!({"id":"lab","models":["m","n"],"model_reasoning_levels":{"n":["low","high"]},"endpoints":{"chat":"https://relay.example.org/v1"}}),
        ] {
            cfg.providers
                .push(nextjson::from_value(p).map_err(anyhow::Error::msg)?);
        }
        cfg.former_providers.insert("old".into(), "lab".into());
        cfg.former_providers
            .insert("mine".into(), "chatgpt-subscription".into());
        cfg.groups.insert(
            "private".into(),
            vec!["chatgpt-subscription/personal".into()],
        );
        cfg.groups
            .insert("nested".into(), vec!["group/private".into()]);
        cfg.groups
            .insert("mixed".into(), vec!["group/nested".into(), "lab/m".into()]);
        let cfg = cfg.renamed_group("mixed", "combined")?;
        config::write_settings(root, &cfg)?;
        let path = root.join("agy-gateway.json");
        let saved=json!({"model":"old/m","effort":"","models":["old/m","gone/temporary","old/n","lab/m","lab/n"]}).to_string();
        fs::write(&path, &saved)?;
        let foreign = json!({"agy.subagent":"keep","codex.provider":"user-defined","qwen.effort":"unrelated","wsl.Ubuntu.24.04.agy.model":"remote","other.model":"unknown"});
        let put_fields = |model: &str, effort: Option<&str>, route: Value| -> Result<()> {
            let mut agents = foreign.clone();
            let fields = agents.as_object_mut().unwrap();
            fields.insert(SUBAGENT.into(), route);
            fields.insert("agy.model".into(), json!(model));
            if let Some(level) = effort {
                fields.insert("agy.effort".into(), json!(level));
            }
            let bundle = BTreeMap::from([
                ("version".into(), json!(2)),
                ("agents".into(), agents),
                ("library".into(), json!({"keep":true})),
            ]);
            *bytes.lock().unwrap() =
                config::encode_backup(&bundle, SECRET, "magpie-backup".into())?;
            Ok(())
        };
        let put = |model: &str, effort: Option<&str>| put_fields(model, effort, json!("keep"));
        let sync = |revision: Option<&str>, scheduled: bool| -> Result<Value> {
            let mut transfer = Transfer::new(&Options {
                url: &url,
                user: "user",
                password: "password",
                passphrase: SECRET,
                revision,
            })?;
            if scheduled {
                transfer.active = Some(&|| true);
            }
            sync_clients(root, &transfer, &[Client::Agy])
        };
        let preview = || sync(None, false);
        put("magpie/old/n", Some("high"))?;
        assert_eq!(sync(None, true)?["skipped"], json!(["agy"]));
        let review = preview()?;
        assert_eq!(review["download"], json!(["agy"]));
        assert!(!review.to_string().contains("user-defined"));
        assert_eq!(fs::read_to_string(&path)?, saved);
        sync(review["revision"].as_str(), false)?;
        let (settings, model) = agy::launch(root, &cfg, None)?;
        assert_eq!(model, "crabforge/lab/n:high");
        let native = crate::json::unique_object(&fs::read(settings.path())?).unwrap();
        let menu = &native["customModelsConfig"]["customModels"];
        assert_eq!(menu.as_object().unwrap().len(), 4);
        assert!(menu.get("crabforge/gone/temporary").is_none());
        let migrated = crate::json::unique_object(&fs::read(&path)?).unwrap();
        assert_eq!(
            migrated["models"],
            json!(["lab/m", "gone/temporary", "lab/n"])
        );
        assert_eq!(preview()?["upload"], json!([]));
        put("magpie/lab/n", None)?;
        assert_eq!(sync(None, true)?["download"], json!(["agy"]));
        assert_eq!(agy::launch(root, &cfg, None)?.1, "crabforge/lab/n");
        assert_eq!(preview()?["upload"], json!([]));
        fs::write(&path, json!({"model":"lab/m","effort":""}).to_string())?;
        for (invalid, effort) in [
            ("magpie/lab/n", "max"),
            ("magpie/gone/n", ""),
            ("google-native", ""),
            ("magpie/mine/personal", ""),
            ("magpie/browser/chatgpt-web", ""),
            ("magpie/group/combined", ""),
            ("magpie/group/mixed", ""),
        ] {
            put(invalid, Some(effort))?;
            let report = sync(None, true)?;
            assert_eq!(report["skipped"], json!(["agy"]), "{invalid} {report}");
            assert_eq!(report["upload"], json!([]));
            assert_eq!(report["download"], json!([]));
            assert!(!report.to_string().contains(invalid));
        }
        put("magpie/lab/n", None)?;
        let report = sync(None, true)?;
        assert_eq!(report["upload"], json!(["agy"]));
        let (format, bundle) = config::decode_backup(&bytes.lock().unwrap(), SECRET)?;
        assert_eq!(format, "magpie-backup");
        assert_eq!(bundle["library"], json!({"keep":true}));
        let fields = &bundle["agents"];
        assert_eq!(fields["agy.model"], json!("magpie/lab/m"));
        assert_eq!(fields["agy.effort"], json!(""));
        for (key, value) in foreign.as_object().unwrap().iter() {
            assert_eq!(fields.get(key), Some(value));
        }
        let baseline = fs::read_dir(root)?
            .flatten()
            .find(|e| e.file_name().to_string_lossy().starts_with("agent-sync-"))
            .unwrap()
            .path();
        // A supported subagent selection can sync even when a pinned lead
        // cannot accept the other machine's model.
        put_fields("magpie/unavailable/lead", None, json!("old/n"))?;
        assert_eq!(sync(None, true)?["skipped"], json!(["agy", SUBAGENT]));
        let review = preview()?;
        assert_eq!(review["download"], json!([SUBAGENT]));
        assert!(config::load(root)?.agy_subagent.is_empty());
        sync(review["revision"].as_str(), false)?;
        assert_eq!(config::load(root)?.agy_subagent, "lab/n");
        let agreed = fs::read(&baseline)?;
        for invalid in [
            json!("group/combined"),
            json!("mine/personal"),
            json!("gone/n"),
            json!({"foreign": true}),
        ] {
            put_fields("magpie/lab/m", None, invalid)?;
            let result = sync(None, true)?;
            assert_eq!(result["skipped"], json!([SUBAGENT]));
            assert_eq!(result["download"], json!([]));
            assert_eq!(fs::read(&baseline)?, agreed);
            assert_eq!(config::load(root)?.agy_subagent, "lab/n");
        }
        put_fields("magpie/lab/m", None, json!(""))?;
        let stale = preview()?;
        let mut changed = config::load(root)?;
        changed.agy_subagent = "lab/m".into();
        config::write_settings(root, &changed)?;
        assert!(
            sync(stale["revision"].as_str(), false)
                .unwrap_err()
                .to_string()
                .contains("both copies changed")
        );
        assert_eq!(fs::read(&baseline)?, agreed);
        put_fields("magpie/lab/m", None, json!("lab/n"))?;
        assert_eq!(sync(None, true)?["upload"], json!([SUBAGENT]));
        let (_, uploaded) = config::decode_backup(&bytes.lock().unwrap(), SECRET)?;
        assert_eq!(uploaded["agents"][SUBAGENT], json!("lab/m"));
        put_fields("magpie/lab/m", None, json!(""))?;
        assert_eq!(sync(None, true)?["download"], json!([SUBAGENT]));
        assert!(config::load(root)?.agy_subagent.is_empty());
        let before = fs::read(&baseline)?;
        fs::write(&path, json!({"model":"lab/n","effort":"high"}).to_string())?;
        let concurrent = json!({"model":"lab/n","effort":"low"}).to_string();
        *race.lock().unwrap() = Some(concurrent.clone());
        let error = sync(None, true).unwrap_err();
        assert!(error.to_string().contains("changed during sync"), "{error}");
        assert_eq!(fs::read_to_string(&path)?, concurrent);
        assert_eq!(fs::read(&baseline)?, before);
        assert!(
            preview()
                .unwrap_err()
                .to_string()
                .contains("both copies changed")
        );
        for model in [
            "chatgpt-subscription/personal",
            "group/combined",
            "browser/chatgpt-web",
        ] {
            changed.agy_subagent = model.to_owned();
            config::write_settings(root, &changed)?;
            fs::write(&path, json!({"model":model,"effort":""}).to_string())?;
            let report = sync(None, true)?;
            assert_eq!(report["skipped"], json!(["agy", SUBAGENT]));
            assert!(!report.to_string().contains(model));
        }
        Ok(())
    };
    tokio::task::spawn_blocking(exercise).await??;
    server.abort();
    Ok(())
}

use anyhow::{Result, ensure};
use nextjson::{Value, json};
use std::{fs, process::Command};

#[test]
fn profile_switch_checks_all_clients_before_publishing_and_preserves_user_settings() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    fs::write(root.join("settings.json"), json!({"providers":[{"id":"p","models":["m","n"],"catalog_specs":{"n":{"prices":{"input":1,"output":4}}},"endpoints":{"chat":"http://127.0.0.1:1/v1"}}]}).to_string())?;
    let opencode = root.join("opencode.jsonc");
    let claude = root.join("crabforge.settings.json");
    let codex = root.join("crabforge.config.toml");
    let run = |args: &[&str]| -> Result<String> {
        let out = Command::new(env!("CARGO_BIN_EXE_carbforge-cli"))
            .arg("--data-dir")
            .arg(root)
            .env("OPENCODE_CONFIG", &opencode)
            .env("CLAUDE_CONFIG_DIR", root)
            .env("CODEX_HOME", root)
            .env("QWEN_HOME", root.join("qwen"))
            .env("GROK_HOME", root.join("grok"))
            .env("CRABFORGE_QWEN", root.join("uninstalled-qwen"))
            .env("PATH", root)
            .args(args)
            .output()?;
        ensure!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        Ok(String::from_utf8(out.stdout)?)
    };
    run(&[
        "profile",
        "save",
        "work",
        "--client",
        "codex=p/n",
        "--client",
        "claude=p/m",
        "--client",
        "opencode=p/m",
        "--client",
        "opencode=p/n",
    ])?;
    assert!(run(&["profile", "save", "work", "--client", "codex=p/missing"]).is_err());
    fs::write(
        &opencode,
        "{\"providers\":{\"crabforge\":{\"package\":\"other\"}}}",
    )?;
    assert!(run(&["profile", "use", "work"]).is_err());
    assert!(!claude.exists() && !codex.exists());
    assert!(!fs::read_dir(root)?.flatten().any(|f| {
        f.file_name()
            .to_string_lossy()
            .starts_with("crabforge-models-")
    }));
    fs::write(
        &opencode,
        "{\n // keep custom settings\n \"theme\": \"system\"\n}\n",
    )?;
    run(&["profile", "use", "work"])?;
    let settings: Value = nextjson::from_slice(&fs::read(&claude)?).unwrap();
    assert_eq!(settings["model"], json!("p/m"));
    assert_eq!(
        settings["modelPicker"]["options"].as_array().unwrap().len(),
        1
    );
    assert!(fs::read_to_string(&codex)?.contains("model = \"p/n\""));
    assert!(fs::read_to_string(&opencode)?.contains("crabforge/p/m"));
    run(&[
        "profile",
        "save",
        "second",
        "--client",
        "opencode=p/n",
        "--client",
        "codex=p/m",
    ])?;
    run(&["profile", "use", "second"])?;
    let text = fs::read_to_string(&opencode)?;
    assert!(
        text.contains("keep custom settings")
            && text.contains("crabforge/p/n")
            && !text.contains("p/m")
    );
    assert!(fs::read_to_string(&codex)?.contains("model = \"p/m\""));
    run(&["profile", "remove", "work"])?;
    assert!(!run(&["profile", "list"])?.contains("work"));
    run(&["model", "price", "p/m", "--input", "2", "--output", "5"])?;
    run(&["model", "alias", "m", "family_a"])?;
    run(&["model", "alias", "family-A", "n"])?;
    assert_eq!(run(&["model", "alias", "M-2026-10-01"])?.trim(), "n");
    assert!(run(&["model", "alias", "n", "m"]).is_err());
    assert!(run(&["model", "alias", "n", "N_20260312"]).is_err());
    assert!(run(&["model", "alias", "p/n", "m"]).is_err());
    assert!(run(&["model", "aliases"])?.contains("family-A"));
    run(&["model", "alias", "family_a", "--reset"])?;
    assert_eq!(run(&["model", "alias", "m"])?.trim(), "family_a");
    assert_eq!(run(&["model", "context", "p/*", "1m"])?.trim(), "1000000");
    assert_eq!(run(&["model", "context", "p/m", "8192"])?.trim(), "8192");
    assert_eq!(run(&["model", "output", "p/m", "32k"])?.trim(), "8192");
    assert_eq!(
        run(&["model", "context", "p/m", "--reset"])?.trim(),
        "1000000"
    );
    assert_eq!(run(&["model", "output", "p/m"])?.trim(), "32000");
    assert!(run(&["model", "output", "p/m", "0"]).is_err());
    assert!(run(&["model", "output", "p/m", "4294967296"]).is_err());
    assert_eq!(run(&["model", "output", "p/m", "--reset"])?.trim(), "null");
    assert!(run(&["model", "price", "p/m", "--input", "NaN", "--output", "3"]).is_err());
    assert!(run(&["model", "price", "p/m"])?.contains("\"output\":5"));
    run(&["model", "price", "p/m", "--clear"])?;
    assert_eq!(run(&["model", "price", "p/m"])?.trim(), "null");
    assert!(run(&["model", "price", "p/n", "1,2,3"]).is_err());
    assert!(run(&["model", "price", "p/n", "0,0,0,0"])?.contains("override"));
    assert!(run(&["model", "prices"])?.contains("p/n"));
    assert!(run(&["model", "price", "p/n", "--reset"])?.contains("catalog"));
    assert_eq!(run(&["model", "prices"])?.trim(), "{}");
    run(&[
        "model",
        "price",
        "p/*",
        "3,4,1,5,7",
        "--tier",
        "1m",
        "9,10,2,8,11",
        "--tier",
        "272k",
        "5,6,1,6,9",
    ])?;
    run(&["provider", "rates", "p", "--rate", "0.5"])?;
    let effective = || -> Result<Value> {
        nextjson::from_str(&run(&["model", "price", "p/n"])?).map_err(anyhow::Error::msg)
    };
    let inherited = effective()?;
    assert_eq!(inherited["source"], json!("provider"));
    assert_eq!(inherited["cache_write_1h"].as_f64(), Some(3.5));
    assert_eq!(inherited["tiers"][0]["above"], json!(272000));
    assert_eq!(inherited["tiers"][1]["prices"]["output"].as_f64(), Some(5.));
    assert!(
        run(&[
            "model", "price", "p/*", "--tier", "1k", "3,4,1,5", "--tier", "1000", "3,4,1,5"
        ])
        .is_err()
    );
    assert_eq!(inherited, effective()?);
    run(&["model", "price", "p/n", "0,0,0,0"])?;
    assert_eq!(effective()?["source"], json!("override"));
    run(&["model", "price", "p/n", "--reset"])?;
    assert_eq!(inherited, effective()?);
    run(&["provider", "rates", "p", "--reset"])?;
    run(&["model", "price", "p/*", "--reset"])?;
    assert_eq!(effective()?["source"], json!("catalog"));
    run(&["model", "window", "opencode", "p/n=350k", "*=500k"])?;
    run(&["model", "window", "codex", "512k"])?;
    run(&["model", "compact", "codex", "300k"])?;
    run(&["model", "compact", "400k"])?;
    run(&["model", "compact-pct", "codex", "75%"])?;
    run(&["model", "compact-pct", "claude", "60"])?;
    for bad in [
        &["model", "compact-pct", "opencode", "50"][..],
        &["model", "compact-pct", "codex", "101"],
        &["model", "compact-pct", "codex", "0"],
        &["model", "window", "foo", "8000"],
        &["model", "window", "codex", "*=0"],
        &["model", "window", "codex", "1m", "*=5k"],
    ] {
        assert!(run(bad).is_err());
    }
    run(&["profile", "use", "second"])?;
    assert!(fs::read_to_string(&opencode)?.contains("350000"));
    let catalog = || -> Result<Value> {
        let text = fs::read_to_string(&codex)?;
        let path = text
            .lines()
            .find_map(|s| s.strip_prefix("model_catalog_json = "))
            .unwrap();
        let path: String = if path.starts_with('\'') {
            path.trim_matches('\'').into()
        } else {
            nextjson::from_str(path).unwrap()
        };
        let catalog: Value = nextjson::from_slice(&fs::read(path)?).unwrap();
        Ok(catalog["models"][0].clone())
    };
    assert_eq!(catalog()?["context_window"], json!(512000));
    assert_eq!(catalog()?["auto_compact_token_limit"], json!(225000));
    run(&["model", "compact", "codex", "off"])?;
    run(&["model", "compact-pct", "codex", "100"])?;
    run(&["profile", "use", "second"])?;
    assert!(catalog()?.get("auto_compact_token_limit").is_none());
    run(&["model", "compact", "codex", "every"])?;
    run(&["model", "compact-pct", "codex", "default"])?;
    run(&["model", "window", "codex", "off"])?;
    run(&["profile", "use", "second"])?;
    assert_eq!(catalog()?["context_window"], json!(1000000));
    assert_eq!(catalog()?["auto_compact_token_limit"], json!(400000));
    run(&["model", "compact-at", "p/*", "500k"])?;
    run(&["model", "compact-at", "p/m", "260k"])?;
    run(&[
        "profile",
        "save",
        "both",
        "--client",
        "claude=p/m",
        "--client",
        "codex=p/m",
    ])?;
    run(&["profile", "use", "both"])?;
    let settings: Value = nextjson::from_slice(&fs::read(&claude)?).unwrap();
    assert_eq!(
        settings["modelSettings"]["p/m"]["autoCompactWindow"],
        json!(260000)
    );
    assert_eq!(
        settings["env"]["CLAUDE_AUTOCOMPACT_PCT_OVERRIDE"],
        json!("60")
    );
    assert_eq!(catalog()?["auto_compact_token_limit"], json!(260000));
    fs::write(
        &claude,
        fs::read_to_string(&claude)?.replace("260000", "199999"),
    )?;
    run(&["model", "compact-at", "p/m", "--reset"])?;
    run(&["profile", "use", "both"])?;
    assert!(fs::read_to_string(&claude)?.contains("199999"));
    assert_eq!(catalog()?["auto_compact_token_limit"], json!(500000));
    assert!(run(&["model", "compact", "qwen", "on"]).is_err());
    run(&["model", "compact", "grok", "off"])?;
    run(&["model", "compact-pct", "grok", "65"])?;
    run(&["model", "compact-pct", "qwen", "70"])?;
    run(&[
        "profile", "save", "native", "--client", "grok=p/m", "--client", "qwen=p/n",
    ])?;
    run(&["profile", "use", "native"])?;
    let grok = fs::read_to_string(root.join("grok/config.toml"))?;
    assert!(grok.contains("auto_compact_threshold_percent = 32"));
    assert!(grok.contains("/agent/grok/v1"));
    let qwen = || -> Result<Value> {
        nextjson::from_slice(&fs::read(root.join("qwen/settings.json"))?)
            .map_err(anyhow::Error::msg)
    };
    assert_eq!(
        qwen()?["context"]["autoCompactThreshold"].as_f64(),
        Some(0.70)
    );
    assert_eq!(qwen()?["model"]["name"], json!("p/n"));
    run(&["model", "compact-pct", "qwen", "default"])?;
    run(&["client-setup", "qwen", "--model", "p/m"])?;
    assert!(qwen()?.get("context").is_none());
    assert_eq!(
        qwen()?["modelProviders"]["openai"]
            .as_array()
            .unwrap()
            .len(),
        2
    );
    Ok(())
}

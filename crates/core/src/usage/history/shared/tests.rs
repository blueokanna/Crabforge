use super::*;
use crate::{
    backup_sync::{Options, Section},
    usage::{self, Tokens, history},
};
use courierust::courierust_http::StatusCode;
use crabforge_test_support::server::{Incoming, IntoResponse, Router, any, serve};
use std::sync::{Arc, Mutex};

const PASS: &str = "fixture daily passphrase";

#[derive(Default)]
struct Storage {
    files: BTreeMap<String, Vec<u8>>,
    reads: usize,
    writes: usize,
    collection: bool,
    fail_readback: bool,
    weak: bool,
    conflict: bool,
    on_write: Option<Box<dyn FnOnce() + Send>>,
    remove_after_read: Option<String>,
}

impl Storage {
    fn handle(&mut self, request: Incoming, s3: bool) -> crabforge_test_support::server::Response {
        let Incoming {
            uri, headers, body, ..
        } = request;
        let auth = headers.get("authorization").unwrap().to_str().unwrap();
        let prefix = if s3 {
            "/base/vault/a%20b/magpie/usage/"
        } else {
            "/dav/magpie/usage/"
        };
        let tag = |b: &[u8]| format!("\"{}\"", hash(b));
        if s3 {
            assert!(auth.starts_with("AWS4-HMAC-SHA256 Credential=fixture/"));
            if let Some(query) = uri.query() {
                assert_eq!(uri.path(), "/base/vault/");
                let token = "continuation-token=a%2Bb%2Fc%3D&";
                assert_eq!(
                    query.trim_start_matches(token),
                    "list-type=2&prefix=a%20b%2Fmagpie%2Fusage%2F"
                );
                let mut xml = String::from(
                    "<ListBucketResult xmlns=\"http://s3.amazonaws.com/doc/2006-03-01/\">",
                );
                if !query.starts_with(token) {
                    xml.push_str("<IsTruncated>true</IsTruncated><NextContinuationToken>a+b/c=</NextContinuationToken>");
                } else {
                    xml.push_str("<IsTruncated>false</IsTruncated>");
                    for (name, bytes) in &self.files {
                        xml.push_str(&format!("<Contents><Key>a b/magpie/usage/{name}</Key><ETag>{}</ETag></Contents>",tag(bytes)));
                    }
                }
                return format!("{xml}</ListBucketResult>").into_response();
            }
        } else {
            assert!(auth.starts_with("Basic "));
            if headers.contains_key("depth") {
                assert_eq!(uri.path(), prefix);
                assert_eq!(headers.get("depth").unwrap().to_str().unwrap(), "1");
                if !self.collection {
                    return StatusCode::NOT_FOUND.into_response();
                }
                let mut rows = String::from(
                    "<d:multistatus xmlns:d=\"DAV:\"><d:response><d:href>https://other.invalid/00000000.magpie-quotas</d:href></d:response>",
                );
                for (name, bytes) in &self.files {
                    rows.push_str(&format!("<d:response><d:href>{prefix}{name}</d:href><d:propstat><d:prop><d:getetag>{}</d:getetag></d:prop></d:propstat></d:response>",tag(bytes).replace('"',"&quot;")));
                }
                return (StatusCode::from_u16(207), format!("{rows}</d:multistatus>"))
                    .into_response();
            }
            if uri.path() == "/dav/magpie/" {
                return StatusCode::METHOD_NOT_ALLOWED.into_response();
            }
            if uri.path() == prefix {
                self.collection = true;
                return StatusCode::CREATED.into_response();
            }
        }
        let name = uri.path().strip_prefix(prefix).unwrap();
        assert!(Object::parse(name).is_some());
        if body.is_empty() && !headers.contains_key("if-match") {
            self.reads += 1;
            if self.remove_after_read.as_deref() == Some(name) {
                self.remove_after_read = None;
                let bytes = self.files.remove(name).unwrap();
                return ([("etag", tag(&bytes))], bytes).into_response();
            }
            return match self.files.get(name) {
                Some(bytes) if self.fail_readback => {
                    self.fail_readback = false;
                    ([("etag", tag(bytes))], vec![0u8]).into_response()
                }
                Some(bytes) if self.weak => {
                    ([("etag", format!("W/{}", tag(bytes)))], bytes.clone()).into_response()
                }
                Some(bytes) => ([("etag", tag(bytes))], bytes.clone()).into_response(),
                None => StatusCode::NOT_FOUND.into_response(),
            };
        }
        if let Some(previous) = self.files.get(name) {
            assert_eq!(
                headers.get("if-match").unwrap().to_str().unwrap(),
                tag(previous)
            )
        } else {
            assert_eq!(headers.get("if-none-match").unwrap().to_str().unwrap(), "*")
        }
        if std::mem::take(&mut self.conflict) {
            return StatusCode::PRECONDITION_FAILED.into_response();
        }
        self.writes += 1;
        if let Some(action) = self.on_write.take() {
            action();
        }
        if body.is_empty() {
            self.files.remove(name);
        } else {
            self.files.insert(name.to_owned(), body.to_vec());
        }
        StatusCode::NO_CONTENT.into_response()
    }
}

fn fixture(root: &Path) -> Result<()> {
    let cfg = config::Config::parse(
        r#"{"usage_history":true,"providers":[{"id":"api","models":["m"],"endpoints":{"chat":"https://example.org/v1"}},{"id":"personal","models":["chatgpt-web"],"web_site":"chatgpt"}]}"#,
    )?;
    config::write_settings(root, &cfg)?;
    fs::create_dir_all(root.join("usage"))?;
    Ok(())
}

fn record(root: &Path, provider: &str, handed_on: bool) -> Result<()> {
    let row = Row {
        at: jiff::Timestamp::now().as_second() as u64,
        provider: provider.into(),
        upstream_model: "m".into(),
        shareable: true,
        model: "local-route".into(),
        agent: Some("codex".into()),
        account: Some("private@example.com".into()),
        gateway_key_id: Some("private-key-id".into()),
        session: Some("secret-session".into()),
        status: if handed_on { 503 } else { 200 },
        handed_on,
        retried: !handed_on,
        tokens: Some(Tokens {
            input: Some(22),
            output: Some(7),
            cache_read: 8,
            cache_write: 4,
            cache_write_1h: 3,
            reasoning: 3,
            estimated_usd: None,
        }),
        ..Default::default()
    };
    history::append(&root.join("usage"), today(), &row)
}

async fn round_trip(s3: bool) -> Result<()> {
    let storage = Arc::new(Mutex::new(Storage::default()));
    let handler = storage.clone();
    let router = Router::new().fallback(any(move |req| {
        let handler = handler.clone();
        async move { handler.lock().unwrap().handle(req, s3) }
    }));
    let socket = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
    let address = socket.local_addr()?;
    let url = if s3 {
        format!("s3://vault/a%20b?endpoint=http://{address}/base&path-style=yes")
    } else {
        format!("http://{address}/dav/")
    };
    let server = tokio::spawn(serve(socket, router));
    let exercise = move || -> Result<()> {
        let a = tempfile::tempdir()?;
        let b = tempfile::tempdir()?;
        let (first, second) = (a.path(), b.path());
        let section = Section::Usage;
        let run = |root: &Path, preview: Option<&Value>| {
            section.synchronize(
                root,
                Options {
                    url: &url,
                    user: "fixture",
                    password: "password",
                    passphrase: PASS,
                    revision: preview.and_then(|v| v["revision"].as_str()),
                },
                preview.map(|_| 15),
            )
        };
        assert!(run(first, None).is_err());
        fixture(first)?;
        fixture(second)?;
        record(first, "api", true)?;
        record(first, "personal", false)?;
        let preview = run(first, None)?;
        assert_eq!(preview["remoteChanges"].as_array().unwrap().len(), 1);
        assert!(!storage.lock().unwrap().collection);
        record(first, "api", false)?;
        assert!(run(first, Some(&preview)).is_err());
        assert_eq!(storage.lock().unwrap().writes, 0);
        let report = usage::Report {
            provider: "api".into(),
            plan: None,
            api_available: None,
            windows: vec![usage::Window::percent("weekly", 30., 604800, None)],
        };
        quotas::Sample::new(&report, "local-credential")
            .unwrap()
            .save(&first.join("usage"))?;
        let preview = run(first, None)?;
        run(first, Some(&preview))?;
        let id = computer(first)?;
        let name = format!("{id}-{}.magpie-usage", today());
        let mut cipher = DataCipher::new(PASS)?;
        {
            let state = storage.lock().unwrap();
            assert_eq!(state.writes, 2);
            let day = &state.files[&name];
            let quotas = &state.files[&format!("{id}.magpie-quotas")];
            assert!(config::decode_backup(day, PASS).is_err());
            let a: Value = nextjson::from_slice(day).unwrap();
            let b: Value = nextjson::from_slice(quotas).unwrap();
            assert_eq!(a["format"], json!("magpie-data"));
            assert_eq!(a["salt"], b["salt"]);
            assert_ne!(a["nonce"], b["nonce"]);
            let data = String::from_utf8(decompress(&cipher.open(day)?, MAX_DAY as usize)?)?;
            assert!(data.contains("\"in\":10"));
            for secret in [
                "private-key-id",
                "private@example.com",
                "local-route",
                "secret-session",
                "personal",
            ] {
                assert!(!data.contains(secret));
            }
            assert!(
                !String::from_utf8(decompress(&cipher.open(quotas)?, MAX_DAY as usize)?)?
                    .contains("local-credential")
            );
        }
        let preview = run(second, None)?;
        assert_eq!(preview["localChanges"].as_array().unwrap().len(), 2);
        assert_eq!(
            history::report_with_shared(second, 1, "device", true)?
                .total
                .attempts,
            0
        );
        run(second, Some(&preview))?;
        assert_eq!(history::report(second, 1, "model")?.total.attempts, 0);
        let report = history::report_with_shared(second, 1, "device", true)?;
        assert_eq!(report.groups[&id].requests, 1);
        assert_eq!(report.total.attempts, 2);
        assert_eq!(report.total.retried, 1);
        assert_eq!(report.total.failed, 0);
        assert_eq!(report.total.tokens.input, Some(44));
        assert_eq!(report.total.tokens.cache_write_1h, 6);
        assert!(
            history::quota_history(second, true)?
                .to_string()
                .contains("\"left\":70")
        );
        assert_eq!(history::quota_history(second, false)?, json!({}));
        let before = storage.lock().unwrap().reads;
        for root in [first, second] {
            section.manage(root, "now", None)?;
        }
        assert_eq!(storage.lock().unwrap().reads, before);
        assert_eq!(storage.lock().unwrap().writes, 2);
        if !s3 {
            let wrong = section.synchronize(
                second,
                Options {
                    url: &url,
                    user: "fixture",
                    password: "password",
                    passphrase: "wrong",
                    revision: None,
                },
                None,
            );
            assert!(wrong.is_err());
            let folder = second.join(FOLDER);
            let snapshot = fs::read(folder.join(INDEX))?;
            let mut tampered = load(&folder)?;
            tampered.entries.get_mut(&name).unwrap().size += 1;
            fs::write(folder.join(INDEX), tampered.encode()?)?;
            assert!(history::report_with_shared(second, 1, "device", true).is_err());
            tampered.proof = None;
            fs::write(folder.join(INDEX), tampered.encode()?)?;
            assert!(history::quota_history(second, true).is_err());
            assert!(history::report_with_shared(second, 1, "device", true).is_err());
            let previous = storage.lock().unwrap().reads;
            section.manage(second, "now", None)?;
            assert_eq!(storage.lock().unwrap().reads, previous + 2);
            assert_eq!(fs::read(folder.join(INDEX))?, snapshot);
            // Simulate a remote deletion after GET, before the new snapshot
            // can replace the previous, complete local report.
            let preview = run(second, None)?;
            let original = storage.lock().unwrap().files[&name].clone();
            storage.lock().unwrap().remove_after_read = Some(name.clone());
            assert!(run(second, Some(&preview)).is_err());
            assert_eq!(fs::read(folder.join(INDEX))?, snapshot);
            assert_eq!(
                history::report_with_shared(second, 1, "device", true)?
                    .total
                    .attempts,
                2
            );
            storage.lock().unwrap().files.insert(name.clone(), original);
            let path = folder.join(&load(&folder)?.entries[&name].digest);
            for damaged in [false, true] {
                if damaged {
                    fs::write(&path, "corrupt")?;
                } else {
                    fs::remove_file(&path)?;
                }
                assert!(history::report_with_shared(second, 1, "device", true).is_err());
                section.manage(second, "now", None)?;
                assert_eq!(
                    history::report_with_shared(second, 1, "device", true)?
                        .total
                        .attempts,
                    2
                );
            }
            assert_eq!(storage.lock().unwrap().writes, 2);
        }
        let expired = today().checked_sub(Span::new().days(90))?;
        let old = format!("{id}-{expired}.magpie-usage");
        let bytes = json!({"day":expired.to_string(),"computer":id,"calls":[]}).to_string();
        let stranger = Publisher::load(second)?.pack(&old, bytes.as_bytes())?;
        storage
            .lock()
            .unwrap()
            .files
            .insert(old.clone(), cipher.seal(Zeroizing::new(stranger))?);
        assert!(section.manage(first, "now", None).is_err());
        assert!(storage.lock().unwrap().files.contains_key(&old));
        assert_eq!(storage.lock().unwrap().writes, 2);
        let owned = Publisher::load(first)?.pack(&old, bytes.as_bytes())?;
        storage
            .lock()
            .unwrap()
            .files
            .insert(old.clone(), cipher.seal(Zeroizing::new(owned))?);
        section.manage(second, "now", None)?;
        assert!(storage.lock().unwrap().files.contains_key(&old));
        section.manage(first, "now", None)?;
        assert!(!storage.lock().unwrap().files.contains_key(&old));
        record(second, "api", false)?;
        storage.lock().unwrap().fail_readback = true;
        assert!(section.manage(second, "now", None).is_err());
        let writes = storage.lock().unwrap().writes;
        section.manage(second, "now", None)?;
        assert_eq!(storage.lock().unwrap().writes, writes);
        assert_eq!(
            history::report_with_shared(second, 1, "model", true)?
                .total
                .attempts,
            3
        );
        if s3 {
            record(first, "api", false)?;
            storage.lock().unwrap().weak = true;
            assert!(section.manage(first, "now", None).is_err());
            assert_eq!(storage.lock().unwrap().writes, writes);
            let root = first.to_path_buf();
            {
                let mut state = storage.lock().unwrap();
                state.weak = false;
                state.conflict = true;
                state.on_write = Some(Box::new(move || record(&root, "api", false).unwrap()));
            }
            section.manage(first, "now", None)?;
            assert_eq!(storage.lock().unwrap().writes, writes + 1);
            section.manage(first, "now", None)?;
            assert_eq!(storage.lock().unwrap().writes, writes + 2);
            let day = decompress(
                &cipher.open(&storage.lock().unwrap().files[&name])?,
                MAX_DAY as usize,
            )?;
            let day: Value = nextjson::from_slice(&day).unwrap();
            assert_eq!(day["calls"].as_array().unwrap().len(), 4);
        } else {
            let root = first.to_path_buf();
            storage.lock().unwrap().on_write = Some(Box::new(move || {
                Section::Usage.manage(&root, "manual", None).unwrap();
            }));
            record(first, "api", false)?;
            let snapshot = fs::read(first.join(FOLDER).join(INDEX))?;
            assert!(section.manage(first, "now", None).is_err());
            assert_eq!(fs::read(first.join(FOLDER).join(INDEX))?, snapshot);
            assert_eq!(section.manage(first, "status", None)?["minutes"], json!(0));
        }
        let writes = storage.lock().unwrap().writes;
        storage.lock().unwrap().files.insert(name, vec![1, 2, 3]);
        assert!(section.manage(second, "now", None).is_err());
        assert_eq!(
            history::report_with_shared(second, 1, "model", true)?
                .total
                .attempts,
            3
        );
        section.manage(second, "off", None)?;
        assert_eq!(
            history::report_with_shared(second, 1, "device", true)?
                .total
                .attempts,
            1
        );
        assert_eq!(storage.lock().unwrap().writes, writes);
        Ok(())
    };
    let result = tokio::task::spawn_blocking(exercise).await?;
    server.abort();
    result
}

#[tokio::test]
async fn webdav_daily_exchange_preserves_local_budgets_and_recovers_after_interruption()
-> Result<()> {
    round_trip(false).await
}

#[tokio::test]
async fn s3_daily_exchange_signs_paginated_prefix_and_conditional_writes() -> Result<()> {
    round_trip(true).await
}

#[test]
fn shared_usage_rejects_ambiguous_records_and_trailing_compressed_data() -> Result<()> {
    let day = today();
    let data = format!(r#"{{"day":"{day}","computer":"abcde123","calls":[]}}"#);
    assert!(wire::normalize(data.as_bytes(), "abcde123", day)?.is_empty());
    assert!(wire::normalize(data.as_bytes(), "abcde124", day).is_err());
    assert!(wire::normalize(data.as_bytes(), "abcde123", day.yesterday()?).is_err());
    for bad in [
        data.replace("[]", r#"[],"c\u0061lls":[]"#),
        data.replace("[]", r#"[{"in":1,"in":2}]"#),
        format!("{data}{{}}"),
        data.replace(
            "[]",
            &format!(
                r#"[{{"t":"{day}T00:00:00Z","source":"reported","rid":"{}"}}]"#,
                "z".repeat(1025)
            ),
        ),
    ] {
        assert!(wire::normalize(bad.as_bytes(), "abcde123", day).is_err());
    }
    let zipped = compress(data.as_bytes())?;
    assert!(decompress(&zipped, 10).is_err());
    assert!(decompress(&[zipped.clone(), zipped].concat(), 4096).is_err());
    Ok(())
}

#[test]
fn request_limit_counts_distinct_ids_after_local_service() -> Result<()> {
    use std::io::Write;
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let folder = config::private_subdirectories(root, &[FOLDER])?;
    let day = today();
    let mut data = Vec::new();
    writeln!(data, r#"{{"rid":"{:064x}"}}"#, 0)?;
    for i in 0..MAX_IDENTIFIERS {
        writeln!(data, "-{i:064x}")?;
    }
    let publish = |data: &[u8]| -> Result<()> {
        let mut index = Index {
            device: "00000000".into(),
            ..Default::default()
        };
        let bytes = compress(data)?;
        let digest = hash(&bytes);
        fs::write(folder.join(&digest), bytes)?;
        index.entries.insert(
            format!("aaaaaaaa-{day}.magpie-usage"),
            Entry {
                version: String::new(),
                digest,
                size: data.len(),
                source: None,
            },
        );
        fs::write(folder.join(INDEX), index.signed(&Publisher::load(root)?)?)?;
        Ok(())
    };
    publish(&data)?;
    visit(root, day, day, |_, _, _| panic!("served twice"))?;
    writeln!(data, "-{MAX_IDENTIFIERS:064x}")?;
    publish(&data)?;
    assert!(visit(root, day, day, |_, _, _| {}).is_err());
    Ok(())
}

#[test]
fn opens_go_gzip_and_aes_gcm_fixture_and_authenticates_the_envelope() -> Result<()> {
    // Produced independently with Go's compress/gzip, crypto/pbkdf2 and cipher.NewGCM.
    let go = r#"{"format":"magpie-data","version":1,"kdf":"pbkdf2-sha256","iterations":600000,"salt":"Zml4dHVyZS1zYWx0LTEyMw==","nonce":"dGVzdG5vbmNlMTIz","data":"9aXN+a5UWdYd5MnlTEsic51o209cTuCGJb6QYzjcdzo1fFmzDnM+iRFM8hLDzsfTnw4TxyT3C52YVa0+um0tCxHd92GkNghDIceRHqHjYLgsiDaX1LUloCm1/QFNU4vaMdpqAkh4WnLsflmlmaCszHemF/BSjRPhEHU+rP138w9auaQ3LbHWVdjcEs6K/lwl8YjzqcK6kw5yYeQ5Gu2Y5ySkwFBO8ziJMQ=="}"#;
    let mut cipher = DataCipher::new(PASS)?;
    let plain = decompress(&cipher.open(go.as_bytes())?, 4096)?;
    let normalized = wire::normalize(&plain, "eeff0001", "2026-06-01".parse()?)?;
    let call: wire::Call = nextjson::from_slice(&normalized).unwrap();
    assert_eq!(call.into_row().tokens.unwrap().input, Some(18));
    for bad in [
        go.replace("9aXN", "AaXN"),
        go.replace("600000", "0"),
        go.replace("magpie-data", "magpie-backup"),
        go.replace("\"version\":1", r#""version":1,"v\u0065rsion":1"#),
        format!("{go}{{}}"),
    ] {
        assert!(cipher.open(bad.as_bytes()).is_err());
    }
    Ok(())
}

#[test]
fn only_eligible_rows_can_be_shared_after_a_provider_id_is_reused() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    fixture(root)?;
    let providers = BTreeSet::from(["api"]);
    for (shareable, model) in [
        (false, "previous-login"),
        (true, "person@example.org"),
        (true, "/home/user/weights"),
        (true, "https://private.example/lib"),
    ] {
        history::append(
            &root.join("usage"),
            today(),
            &Row {
                shareable,
                provider: "api".into(),
                upstream_model: model.into(),
                ..Default::default()
            },
        )?;
    }
    assert!(wire::own(root, today(), "01234567", &providers)?.is_none());
    assert_eq!(history::report(root, 1, "model")?.total.attempts, 4);
    Ok(())
}

#[test]
fn reported_calls_settle_by_served_id_cost_tokens_and_device() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    fixture(root)?;
    let folder = config::private_subdirectories(root, &[FOLDER])?;
    let mut index = Index {
        device: "00000000".into(),
        ..Default::default()
    };
    let day = today();
    let timestamp = jiff::Timestamp::now().to_string();
    for (device, cost, tokens, served) in [
        ("22222222", 2, 5, vec![]),
        ("11111111", 1, 4, vec!["plugin:served"]),
    ] {
        let record = |id: &str, n: i64, price: i64| json!({"t":timestamp,"status":200,"provider":"p","model":"m","rid":id,"source":"reported","cost":price,"in":n,"session":"private-session","providerAccount":"private@example.com"});
        let plain=json!({"computer":device,"day":day.to_string(),"served":served,"calls":[record("plugin:served",100,100),record("plugin:cost",20-tokens,cost),record("plugin:tokens",tokens,1),record("plugin:tie",1,1)]}).to_string();
        let data = wire::normalize(plain.as_bytes(), device, day)?;
        let text = std::str::from_utf8(&data)?;
        assert!(!text.contains("plugin:") && !text.contains("private"));
        let bytes = compress(&data)?;
        let digest = hash(&bytes);
        fs::write(folder.join(&digest), bytes)?;
        index.entries.insert(
            format!("{device}-{day}.magpie-usage"),
            Entry {
                version: String::new(),
                digest,
                size: data.len(),
                source: None,
            },
        );
    }
    fs::write(folder.join(INDEX), index.signed(&Publisher::load(root)?)?)?;
    let report = history::report_with_shared(root, 1, "device", true)?;
    assert_eq!(report.total.requests, 3);
    assert_eq!(report.total.tokens.estimated_usd, Some(4.));
    assert_eq!(report.groups["11111111"].tokens.input, Some(1));
    assert_eq!(report.groups["22222222"].tokens.input, Some(20));
    assert!(history::report_with_shared(root, 1, "gateway-key", true).is_err());
    let mut csv = Vec::new();
    history::csv(root, 1, &mut csv)?;
    assert_eq!(String::from_utf8(csv)?.lines().count(), 1);
    Ok(())
}

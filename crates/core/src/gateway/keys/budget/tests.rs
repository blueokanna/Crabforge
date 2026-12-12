use super::*;
use crate::gateway::keys::{Access, manage};

fn authorized(root: &Path, id: &str) -> Result<Access> {
    let entry = load(root)?.into_iter().find(|e| e.id == id).unwrap();
    Ok(Access {
        id: id.into(),
        policy: entry.policy(root)?.0,
        ..Default::default()
    })
}

#[tokio::test]
async fn queued_admission_rechecks_permissions_and_secret_but_settles_started_work() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let key = manage(root, "add", "", "Review", vec![], vec![])?;
    let id = key["id"].as_str().unwrap();
    configure(root, id, "total", Some(300), None, false)?;
    let queue = Arc::new(Queue::default());
    let initial = authorized(root, id)?;
    let Admission::Allowed(Some(started)) =
        admit(&queue, root, &initial, None, Default::default(), 20, None).await?
    else {
        panic!()
    };
    manage(root, "rotate", id, "", vec![], vec![])?;
    assert!(
        admit(&queue, root, &initial, None, Default::default(), 20, None)
            .await
            .is_err()
    );
    let second = authorized(root, id)?;
    manage(root, "models", id, "", vec!["none".into()], vec![])?;
    assert!(
        admit(&queue, root, &second, None, Default::default(), 20, None)
            .await
            .is_err()
    );
    started.add(
        "p/m",
        Tokens {
            input: Some(7),
            ..Default::default()
        },
    );
    drop(started);
    queue.flush().await;
    let info = configure(root, id, "list", None, None, false)?;
    assert_eq!(info["limits"][0]["usedTokens"], json!(7));
    assert_eq!(info["limits"][0]["reservedTokens"], json!(0));
    Ok(())
}

#[tokio::test]
async fn scoped_holds_compete_at_selection_without_charging_unused_routes() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    config::save(
        root,
        &config::snapshot(root)?,
        r#"{"providers":[{"id":"work","models":["m","n"],"endpoints":{"chat":"http://127.0.0.1:1/v1"}}]}"#,
    )?;
    let key = manage(root, "add", "", "Pool", vec![], vec![])?;
    let id = key["id"].as_str().unwrap();
    for model in ["work/m", "work/n"] {
        edit(
            root,
            id,
            "total",
            Options {
                tokens: Some(10),
                models: vec![model.into()],
                add: true,
                ..Default::default()
            },
        )?;
    }
    let access = authorized(root, id)?;
    let queues = [Arc::new(Queue::default()), Arc::new(Queue::default())];
    let allowed = |result| match result {
        Admission::Allowed(Some(r)) => r,
        _ => panic!("expected admission"),
    };
    let first = allowed(
        admit(
            &queues[0],
            root,
            &access,
            None,
            Default::default(),
            40,
            None,
        )
        .await?,
    );
    let other = allowed(
        admit(
            &queues[1],
            root,
            &access,
            None,
            Default::default(),
            40,
            None,
        )
        .await?,
    );
    let (a, b) = tokio::join!(
        first.select(&access, "work", "m", 40, || None),
        other.select(&access, "work", "m", 40, || None)
    );
    let (winner, loser) = match (a?, b?) {
        (None, Some(_)) => (first, other),
        (Some(_), None) => (other, first),
        _ => panic!("a single reservation must win"),
    };
    assert!(
        winner
            .select(&access, "work", "m", 40, || None)
            .await?
            .is_none()
    );
    let view = || configure(root, id, "list", None, None, false);
    let snapshot = view()?;
    assert_eq!(snapshot["limits"][0]["reservedTokens"], json!(10));
    assert_eq!(snapshot["limits"][1]["reservedTokens"], json!(0));
    assert!(
        loser
            .select(&access, "work", "n", 40, || None)
            .await?
            .is_none()
    );
    assert_eq!(view()?["limits"][1]["reservedTokens"], json!(10));
    winner.add(
        "work/m",
        Tokens {
            input: Some(3),
            ..Default::default()
        },
    );
    loser.add(
        "work/n",
        Tokens {
            output: Some(7),
            ..Default::default()
        },
    );
    drop((winner, loser));
    for queue in queues {
        queue.flush().await;
    }
    let final_state = view()?;
    for (i, n) in [3, 7].into_iter().enumerate() {
        assert_eq!(final_state["limits"][i]["usedTokens"], json!(n));
        assert_eq!(final_state["limits"][i]["reservedTokens"], json!(0));
    }
    Ok(())
}

#[tokio::test]
async fn unpriced_group_estimates_pick_up_the_selected_tariff_once() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let key = manage(root, "add", "", "Pool", vec![], vec![])?;
    let id = key["id"].as_str().unwrap();
    configure(root, id, "total", None, Some(0.001), false)?;
    let access = authorized(root, id)?;
    let queue = Arc::new(Queue::default());
    let admit_group = || admit(&queue, root, &access, None, Default::default(), 400, None);
    let Admission::Allowed(Some(a)) = admit_group().await? else {
        panic!()
    };
    let Admission::Allowed(Some(b)) = admit_group().await? else {
        panic!()
    };
    let price = || {
        Some(Prices {
            input: 10.,
            output: 20.,
            cache_read: None,
            cache_write: None,
            cache_write_1h: None,
        })
    };
    assert!(a.select(&access, "p", "m", 400, price).await?.is_none());
    assert!(a.select(&access, "p", "m", 400, price).await?.is_none());
    assert!(b.select(&access, "p", "m", 400, price).await?.is_some());
    let view = configure(root, id, "list", None, None, false)?;
    assert_eq!(view["limits"][0]["reservedCost"].as_f64(), Some(0.001));
    assert_eq!(view["limits"][0]["reservedTokens"], json!(200));
    drop(a);
    assert!(b.select(&access, "p", "m", 400, price).await?.is_none());
    drop(b);
    queue.flush().await;
    Ok(())
}

#[tokio::test]
async fn fallback_updates_the_existing_estimate_and_rechecks_prior_usage_and_resets() -> Result<()>
{
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let key = manage(root, "add", "", "Fallback", vec![], vec![])?;
    let id = key["id"].as_str().unwrap();
    let access = authorized(root, id)?;
    let queue = Arc::new(Queue::default());
    check_unlimited(&queue, root, &access).await?;
    configure(root, id, "total", Some(150), Some(0.005), false)?;
    assert!(
        check_unlimited(&queue, root, &access)
            .await
            .unwrap_err()
            .is::<Revoked>()
    );
    let view = || configure(root, id, "list", None, None, false);
    let price = |input| {
        Some(Prices {
            input,
            output: 0.,
            cache_read: None,
            cache_write: None,
            cache_write_1h: None,
        })
    };
    let Admission::Allowed(Some(request)) =
        admit(&queue, root, &access, None, Default::default(), 400, None).await?
    else {
        panic!()
    };
    assert!(
        request
            .select(&access, "p", "classifier", 40, || price(2.))
            .await?
            .is_none()
    );
    assert_eq!(view()?["limits"][0]["reservedCost"].as_f64(), Some(0.00002));
    request.add(
        "p/classifier",
        Tokens {
            input: Some(30),
            cache_read: 10,
            estimated_usd: Some(0.00004),
            ..Default::default()
        },
    );
    for _ in 0..2 {
        assert!(
            request
                .select(&access, "p", "expensive", 400, || price(30.))
                .await?
                .is_none()
        );
        let v = view()?;
        assert_eq!(v["limits"][0]["reservedCost"].as_f64(), Some(0.00304));
        assert_eq!(v["limits"][0]["reservedTokens"], json!(120));
    }
    request.add(
        "p/expensive",
        Tokens {
            input: Some(130),
            ..Default::default()
        },
    );
    assert!(
        request
            .select(&access, "p", "other", 400, || price(20.))
            .await?
            .is_some()
    );
    configure(root, id, "reset", None, None, false)?;
    assert!(
        matches!(request.select(&access,"p","other",400,||price(20.)).await,Err(e) if e.is::<Revoked>())
    );
    drop(request);
    queue.flush().await;
    assert_eq!(view()?["limits"][0]["usedTokens"], json!(0));
    Ok(())
}

#[tokio::test]
async fn abandoned_holds_are_recovered_without_releasing_another_stream() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let key = manage(root, "add", "", "Budget", vec![], vec![])?;
    let id = key["id"].as_str().unwrap();
    configure(root, id, "total", Some(30), None, false)?;
    let queue = Arc::new(Queue::default());
    let access = authorized(root, id)?;
    let Admission::Allowed(Some(first)) =
        admit(&queue, root, &access, None, Default::default(), 40, None).await?
    else {
        panic!()
    };
    let Admission::Allowed(Some(second)) =
        admit(&queue, root, &access, None, Default::default(), 80, None).await?
    else {
        panic!()
    };
    assert_eq!(
        configure(root, id, "list", None, None, false)?["limits"][0]["leftTokens"],
        json!(0)
    );
    // Simulate a process exit after publishing its reservation. Leave the
    // marker on disk, release the OS lock, and skip normal settlement.
    let abandoned = first.charge.lock().unwrap().take().unwrap();
    let (file, path) = abandoned.lease._file.keep()?;
    drop(file);
    let view = configure(root, id, "list", None, None, false)?;
    assert_eq!(view["limits"][0]["reservedTokens"], json!(20));
    assert!(!path.exists());
    second.add(
        "p/m",
        Tokens {
            input: Some(14),
            ..Default::default()
        },
    );
    drop(second);
    queue.flush().await;
    let view = configure(root, id, "list", None, None, false)?;
    assert_eq!(view["limits"][0]["leftTokens"], json!(16));
    Ok(())
}

#[tokio::test]
async fn registry_outage_defers_settlement_and_recovers_it_once() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let key = manage(root, "add", "", "Retry", vec![], vec![])?;
    let id = key["id"].as_str().unwrap();
    configure(root, id, "total", Some(20), None, false)?;
    let queue = Arc::new(Queue::default());
    let access = authorized(root, id)?;
    let Admission::Allowed(Some(request)) =
        admit(&queue, root, &access, None, Default::default(), 32, None).await?
    else {
        panic!()
    };
    request.add(
        "p/m",
        Tokens {
            input: Some(12),
            output: Some(10),
            cache_read: 2,
            ..Default::default()
        },
    );
    let registry = root.join(super::super::FILE);
    let saved = root.join("offline");
    fs::rename(&registry, &saved)?;
    fs::create_dir(&registry)?;
    drop(request);
    queue.flush().await;
    fs::remove_dir(&registry)?;
    fs::rename(saved, &registry)?;
    let queue = Arc::new(Queue::default());
    assert!(matches!(
        admit(&queue, root, &access, None, Default::default(), 4, None).await?,
        Admission::Spent(_)
    ));
    for _ in 0..2 {
        let status = configure(root, id, "list", None, None, false)?;
        assert_eq!(status["limits"][0]["usedTokens"], json!(20));
        assert_eq!(status["limits"][0]["reservedTokens"], json!(0));
    }
    assert!(!fs::read_dir(root)?.flatten().any(|file| {
        file.file_name()
            .to_string_lossy()
            .starts_with(".gateway-hold-")
    }));
    Ok(())
}

#[test]
fn cycles_keep_their_anchor_and_calendar_boundaries() -> Result<()> {
    for invalid in ["0h", "-5d", "3651d", "8761h", "00d", "7m", "day "] {
        assert!(end(invalid, 0, 0).is_err());
    }
    assert_eq!(end("total", 0, 0)?, None);
    assert_eq!(end("5h", 19 * 3600, 60)?, Some(20 * 3600 + 60));
    assert_eq!(end("2d", 8 * 86400 + 1, 1)?, Some(10 * 86400 + 1));
    let zone = TimeZone::system();
    let local =
        |day: jiff::civil::Date, h| zone.to_timestamp(day.at(h, 0, 0, 0)).unwrap().as_second();
    let now = local(jiff::civil::date(2026, 12, 12), 11);
    for (period, next) in [
        ("day", jiff::civil::date(2026, 12, 13)),
        ("week", jiff::civil::date(2026, 12, 14)),
        ("month", jiff::civil::date(2027, 1, 1)),
    ] {
        assert_eq!(end(period, now, now)?, Some(local(next, 0)));
    }
    Ok(())
}

#[tokio::test]
async fn separate_gateway_instances_share_reservations_and_resets_invalidate_inflight_charges()
-> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let key = manage(root, "add", "", "Budget", vec![], vec![])?;
    let id = key["id"].as_str().unwrap();
    let a = Arc::new(Queue::default());
    let b = Arc::new(Queue::default());
    configure(root, id, "total", Some(10), None, false)?;
    edit(
        root,
        id,
        "5h",
        Options {
            cost: Some(0.5),
            count_cache: true,
            add: true,
            ..Default::default()
        },
    )?;
    let access = authorized(root, id)?;
    let (first, second) = tokio::join!(
        admit(&a, root, &access, None, Default::default(), 40, None),
        admit(&b, root, &access, None, Default::default(), 40, None)
    );
    let guard = match (first?, second?) {
        (Admission::Allowed(Some(x)), Admission::Spent(Refusal { until: None, .. }))
        | (Admission::Spent(Refusal { until: None, .. }), Admission::Allowed(Some(x))) => x,
        _ => panic!("only one in-flight reservation must fit"),
    };
    let counts = Tokens {
        input: Some(8),
        cache_read: 4,
        output: Some(4),
        estimated_usd: Some(0.5),
        ..Default::default()
    };
    guard.add("p/m", counts);
    drop(guard);
    tokio::join!(a.flush(), b.flush());
    let view = configure(root, id, "list", None, None, false)?;
    assert_eq!(view["limits"][0]["usedTokens"], json!(8));
    assert_eq!(view["limits"][1]["usedTokens"], json!(12));
    assert_eq!(view["limits"][1]["reservedTokens"], json!(0));
    assert!(matches!(
        admit(&b, root, &access, None, Default::default(), 4, None).await?,
        Admission::Spent(Refusal { until: Some(_), .. })
    ));
    configure(root, id, "5h", None, Some(1.0), true)?;
    let Admission::Allowed(Some(guard)) =
        admit(&b, root, &access, None, Default::default(), 4, None).await?
    else {
        panic!("raised cap should admit")
    };
    configure(root, id, "reset", None, None, false)?;
    guard.add("p/m", counts);
    drop(guard);
    b.flush().await;
    let view = configure(root, id, "list", None, None, false)?;
    assert_eq!(view["limits"][0]["usedTokens"], json!(0));
    assert_eq!(view["limits"][1]["reservedTokens"], json!(0));
    Ok(())
}

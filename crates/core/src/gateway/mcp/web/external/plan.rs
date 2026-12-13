//! A coding plan's search service shares its selected model's credential,
//! capacity and model-scoped budgets.
use super::*;
use tokio::sync::OwnedSemaphorePermit;

mod glm;

enum Kind {
    Kimi,
    Glm,
}

pub(in crate::gateway::mcp) struct Plan {
    pub(super) target: Target,
    url: Url,
    kind: Kind,
}

impl Search {
    // A model's wire selection is still checked by destination(). Rule out
    // unrelated providers before trying four APIs for every catalog entry.
    pub(in crate::gateway::mcp::web) fn may_have_plan(p: &crate::config::Provider) -> bool {
        let e = &p.endpoints;
        !p.remote_gateway
            && !p.key_env.is_empty()
            && e.vertex.is_none()
            && [&e.chat, &e.responses, &e.anthropic]
                .into_iter()
                .any(|base| {
                    Url::parse(base).is_ok_and(|url| {
                        matches!(
                            url.host_str(),
                            Some("api.kimi.ai" | "api.kimi.com" | "api.z.ai" | "open.bigmodel.cn")
                        )
                    })
                })
    }

    pub(in crate::gateway::mcp::web) fn plan_endpoint(url: &Url, chat: &str) -> bool {
        crate::config::kimi_code(url) || glm::recognizes(url, chat)
    }

    pub(in crate::gateway::mcp::web) fn plan(gw: &Gateway, target: Target) -> Option<Self> {
        let provider = &gw.config.providers[target.provider];
        if !target.protocols.text {
            return None;
        }
        let (url, kind) = Self::destination(provider, &provider.models[target.model])?;
        Some(Self::Plan(Plan { target, url, kind }))
    }

    pub(in crate::gateway::mcp::web) fn supports_plan(
        provider: &crate::config::Provider,
        model: &str,
    ) -> bool {
        Self::destination(provider, model).is_some()
    }

    fn destination(provider: &crate::config::Provider, model: &str) -> Option<(Url, Kind)> {
        if provider.remote_gateway || provider.key_env.is_empty() {
            return None;
        }
        // Use the same native endpoint selection as model routing. A renamed
        // provider or model is fine. Never infer the destination from an ID.
        let mut url = Wire::NATIVE.into_iter().find_map(|wire| {
            let Destination::Upstream(url, _, None) = wire.api()?.destination(provider, model)?
            else {
                return None;
            };
            Some(url)
        })?;
        if url.scheme() != "https"
            || url.port().is_some()
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return None;
        }
        let kind = if crate::config::kimi_code(&url)
            && matches!(
                url.path(),
                "/coding/v1/responses" | "/coding/v1/chat/completions" | "/coding/v1/messages"
            ) {
            url.set_path("/coding/v1/search");
            Kind::Kimi
        } else if glm::recognizes(&url, &provider.endpoints.chat) {
            url.set_path(glm::PATH);
            Kind::Glm
        } else {
            return None;
        };
        url.set_query(None);
        url.set_fragment(None);
        Some((url, kind))
    }
}

impl Plan {
    pub(super) async fn ask(
        self,
        gw: &Gateway,
        caller: &Caller<'_>,
        scope: lanes::Scope<'_>,
        query: Arc<Query>,
        run: &WebRun<'_>,
    ) -> Result<Vec<Source>> {
        let p = &gw.config.providers[self.target.provider];
        let model = &p.models[self.target.model];
        let mut choice = scope.lane(p)?;
        choice.set_target(self.target);
        let (_, lease) = scope.take(&[choice]).await?;
        let dispatch = Dispatch {
            gw,
            caller,
            run,
            plan: &self,
            client: lanes::Client {
                scope,
                lease: &lease,
                model,
            },
        };
        let pages = match self.kind {
            Kind::Kimi => dispatch.kimi(query).await?,
            Kind::Glm => glm::search(&dispatch, query).await?,
        };
        lease.answered();
        Ok(pages)
    }
}

struct Dispatch<'a> {
    gw: &'a Gateway,
    caller: &'a Caller<'a>,
    run: &'a WebRun<'a>,
    plan: &'a Plan,
    client: lanes::Client<'a>,
}

struct Submission<'a> {
    attempt: Exchange<'a>,
    keys: Arc<Keys>,
    permit: OwnedSemaphorePermit,
}

impl Dispatch<'_> {
    async fn submit(
        &self,
        request: &mut Request<Vec<Bytes>>,
        operation: &'static str,
    ) -> Result<Submission<'_>> {
        let gw = self.gw;
        let target = self.plan.target;
        let p = &gw.config.providers[target.provider];
        let ((permit, keys, id, auth), wait) = self
            .client
            .admit(|| async {
                let permit = gw.mcp.searches.permits.clone().acquire_owned().await?;
                self.client.scope.revalidate().await?;
                let keys = Arc::new(Zeroizing::new(vec![
                    crate::config::provider_key(&gw.root, &p.key_env)
                        .ok()
                        .flatten()
                        .context("Search plan credential unavailable")?,
                ]));
                let key = &keys[0];
                crate::config::validate_provider_key(key)?;
                let id = accounts::key_id(gw, key);
                ensure!(
                    self.client.lease.matches_key(&id)
                        && self
                            .caller
                            .access
                            .accounts(target.provider)
                            .is_none_or(|grants| grants.contains_key(&id)),
                    "Search plan account unavailable"
                );
                let auth = bearer(key)?;
                Ok((permit, keys, id, auth))
            })
            .await?;
        request.headers_mut().insert(header::AUTHORIZATION, auth);
        let queued = if self.run.submitted() {
            wait
        } else {
            wait.saturating_add(self.client.lease.queued_ms)
        };
        Ok(Submission {
            attempt: self.run.plan_exchange(operation, id, queued),
            keys,
            permit,
        })
    }

    async fn kimi(&self, query: Arc<Query>) -> Result<Vec<Source>> {
        let mut request = post(
            self.plan.url.as_str(),
            json!({
                "text_query":query.scoped(), "limit":query.count,
                "enable_page_crawling":false, "timeout_seconds":30
            }),
        )?;
        headers(&mut request);
        let Submission {
            attempt,
            keys,
            permit,
        } = self.submit(&mut request, "web_search").await?;
        let outcome = timed(
            attempt,
            exchange(&self.gw.client, request, Format::Kimi, query, keys, permit),
        )
        .await?;
        match outcome {
            Outcome::Pages(_, pages) => Ok(pages),
            Outcome::Failed(status) | Outcome::Refused(status, _) => {
                anyhow::bail!("Kimi Code search failed (HTTP {status})")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        config,
        gateway::{
            self, keys,
            mcp::web::{self, Backend, Operation, Policy, Purpose},
        },
        usage::history,
    };
    use crabforge_test_support::server::{Incoming, Router, post, serve};

    #[tokio::test]
    async fn plan_uses_the_selected_credential_and_revalidates_queued_searches() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let root = dir.path();
        let model = "team/local";
        let secret = "synthetic-plan-key";
        let cfg = json!({"mcp_router":true,"web_search":model,"usage_history":true,
            "redact_requests":true,"restore_redactions":true,
            "providers":[{"id":"team","models":["local"],"model_ids":{"local":"kimi-for-coding"},
                "max_concurrency":1,"endpoints":{"responses":"https://api.kimi.ai/coding/v1"}},
                {"id":"china","models":["m"],"key_env":"KIMI_TEST_CN","endpoints":{"anthropic":"https://api.kimi.com/coding"}},
                {"id":"kimi-code","models":["m"],"key_env":"KIMI_TEST_RELAY","endpoints":{"chat":"https://relay.example/coding/v1"}}]});
        config::save_with_provider_key(
            root,
            &config::snapshot(root)?,
            &cfg.to_string(),
            "team",
            secret,
        )?;
        let gw = gateway::router(
            config::load(root)?,
            "owner".into(),
            Default::default(),
            root,
        )?;
        let owner = keys::Access::default();
        assert!(web::backend(&gw, &owner, "auto").is_none());
        assert!(web::backend(&gw, &owner, "provider:kimi-code").is_none());
        assert!(matches!(
            web::backend(&gw, &owner, "team"),
            Some(Backend::External(Search::Plan(_)))
        ));
        assert!(matches!(
            web::backend(&gw, &owner, "kimi-code/m"),
            Some(Backend::Model(Wire::Chat, _))
        ));
        let Some(Backend::External(Search::Plan(china))) = web::backend(&gw, &owner, "china/m")
        else {
            anyhow::bail!("missing China route")
        };
        assert_eq!(china.url.as_str(), "https://api.kimi.com/coding/v1/search");
        let issued = keys::manage_scoped(
            root,
            "add",
            "",
            "Plan",
            keys::Scope {
                models: vec![model.into()],
                mcp: vec!["crabforge:web-search/web_search".into()],
                ..Default::default()
            },
            None,
        )?;
        let id = issued["id"].as_str().unwrap();
        keys::budget::edit(
            root,
            id,
            "total",
            keys::budget::Options {
                tokens: Some(1000),
                models: vec![model.into()],
                ..Default::default()
            },
        )?;
        let access = keys::authenticate(&gw, issued["key"].as_str().unwrap().as_bytes())
            .await
            .unwrap();
        assert!(web::backend(&gw, &access, "china/m").is_none());
        assert!(web::backend(&gw, &access, "provider:china").is_none());
        let headers = http::HeaderMap::new();
        let mut caller = Caller::new(None, &headers, access);
        caller.tool_policy = Some(Policy {
            configured: model,
            network: false,
            codex: false,
            purpose: Purpose::Web(Wire::External),
        });

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await?;
        let addr = listener.local_addr()?;
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel();
        let routes=Router::new().route("/coding/v1/search",post(move |req:Incoming| {
            let query:Value=nextjson::from_slice(&req.body).unwrap();
            tx.send(req).unwrap();
            async move {json!({"search_results":[
                {"url":"https://elsewhere.example/"},
                {"url":"https://docs.example.org/page","title":"<b>Found</b>","content":query["text_query"],"snippet":"unused","date":"2026-04-03"},
                {"url":"https://docs.example.org/page/#a"},
                {"url":"https://example.org/news","snippet":"second"}
            ]}).to_string()}
        }));
        let server = tokio::spawn(serve(listener, routes));
        let operation = || -> Result<_> {
            let Some(Backend::External(Search::Plan(mut plan))) =
                web::backend(&gw, &caller.access, model)
            else {
                anyhow::bail!("missing plan")
            };
            assert_eq!(plan.url.as_str(), "https://api.kimi.ai/coding/v1/search");
            // The production endpoint is derived exclusively from the provider.
            plan.url = Url::parse(&format!("http://{addr}{}", plan.url.path()))?;
            let query = Query::parse(
                &json!({"query":"contact reader@example.org", "count":2, "allowed_domains":["example.org"]}),
                6,
            )?;
            Ok(Operation::Search(query, Search::Plan(plan)))
        };
        let deadline = tokio::time::Instant::now() + Duration::from_secs(120);
        let answer = web::standalone(&gw, &caller, &headers, operation()?, deadline).await?;
        for field in ["Found", "2026-04-03", "reader@example.org", "second"] {
            assert!(answer.contains(field), "{answer}");
        }
        assert!(!answer.contains("elsewhere") && !answer.contains("unused"));
        let req = rx.try_recv()?;
        assert_eq!(req.headers["authorization"], format!("Bearer {secret}"));
        let wire: Value = nextjson::from_slice(&req.body).unwrap();
        assert_eq!(wire["limit"], json!(2));
        assert_eq!(wire["timeout_seconds"], json!(30));
        assert_eq!(wire["enable_page_crawling"], json!(false));
        let text = wire["text_query"].as_str().unwrap();
        assert!(text.contains("site:example.org") && !text.contains('@'));
        gw.key_queue.flush().await;
        let limits = || keys::budget::configure(root, id, "list", None, None, false);
        assert_eq!(limits()?["limits"][0]["usedTokens"], json!(0));
        let scope = lanes::Scope::new(&gw, &owner, None, None);
        let (_, held) = scope.take(&[scope.lane(&gw.config.providers[0])?]).await?;
        {
            let queued = web::standalone(&gw, &caller, &headers, operation()?, deadline);
            tokio::pin!(queued);
            let wait = async {
                while !gw.lanes.view(&owner).data.values().any(|v| v.waiting > 0) {
                    tokio::task::yield_now().await;
                }
            };
            tokio::select! {
                result=&mut queued => anyhow::bail!("unexpected early result {result:?}"),
                result=tokio::time::timeout(Duration::from_secs(5),wait) => result?,
            }
            assert!(limits()?["limits"][0]["reservedTokens"].as_u64().unwrap() > 0);
            config::save_with_provider_key(
                root,
                &config::snapshot(root)?,
                &cfg.to_string(),
                "team",
                "replacement",
            )?;
            gw.lanes.configure(&Arc::new(config::load(root)?));
            assert!(
                tokio::time::timeout(Duration::from_secs(2), queued)
                    .await?
                    .is_err()
            );
        }
        drop(held);
        gw.key_queue.flush().await;
        assert_eq!(limits()?["limits"][0]["reservedTokens"], json!(0));
        assert!(rx.try_recv().is_err());
        server.abort();
        drop(gw);
        let report = history::report(root, 1, "model")?;
        assert_eq!(report.groups["team/web_search"].requests, 1);
        assert_eq!(report.total.measured, 0);
        Ok(())
    }
}

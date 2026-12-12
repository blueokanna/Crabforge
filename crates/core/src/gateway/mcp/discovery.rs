//! Collect a hub catalog in bounded parallel batches. A server contributes
//! only after all its pages have passed validation on the same connection.
use super::{
    Config, Dispatch,
    about::{self, Card, Summary},
    library,
    search::{Definition, Generation, Generations},
};
use anyhow::{Context, Result, ensure};
use futures_util::{StreamExt, stream::FuturesUnordered};
use nextjson::{Value, json};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::ControlFlow,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};
use tokio::time::{Instant, timeout_at};

const PARALLEL: usize = 4;
const LIST_WAIT: Duration = Duration::from_secs(40);

#[derive(Clone, Copy, PartialEq)]
enum Purpose {
    Guidance,
    Catalog,
}

struct Listing {
    tools: Vec<Definition>,
    generation: Generation,
    card: Arc<Card>,
}

#[derive(Default)]
struct Limits {
    count: AtomicUsize,
    size: AtomicUsize,
}

impl Limits {
    fn charge(&self, tool: &Value) -> Result<()> {
        struct Size(usize);
        impl nextjson::Write for Size {
            fn write_all(&mut self, bytes: &[u8]) -> nextjson::Result<()> {
                self.0 += bytes.len();
                Ok(())
            }
        }
        let mut bytes = Size(1);
        nextjson::to_writer(&mut bytes, tool).map_err(anyhow::Error::msg)?;
        self.count.fetch_add(1, Ordering::Relaxed);
        self.size.fetch_add(bytes.0, Ordering::Relaxed);
        self.check()
    }

    fn check(&self) -> Result<()> {
        ensure!(
            self.size.load(Ordering::Relaxed) <= super::super::BODY_LIMIT
                && self.count.load(Ordering::Relaxed) <= 8192,
            "tool catalog too large"
        );
        Ok(())
    }
}

impl Dispatch<'_> {
    async fn list_server<'a>(
        &self,
        name: &'a str,
        config: &Config,
        limits: &Limits,
        purpose: Purpose,
    ) -> Result<(&'a str, Listing)> {
        let mut cursors = BTreeSet::new();
        let mut names = BTreeSet::new();
        let mut tools = Vec::new();
        let mut summary = Summary::default();
        let (card, generation) = self
            .exchange(name, config, "tools/list", json!({}), |mut reply, card| {
                let Some(Value::Array(page)) =
                    reply.as_object_mut().and_then(|o| o.remove("tools"))
                else {
                    anyhow::bail!("missing tools")
                };
                for mut tool in page {
                    let short = tool
                        .get("name")
                        .and_then(Value::as_str)
                        .context("missing tool name")?;
                    if config.disabled_tools.contains(short) || !self.access.tool(name, short) {
                        continue;
                    }
                    summary.push(short, tool.get("description"));
                    let full = if self.hub {
                        format!("{name}__{short}")
                    } else {
                        short.to_owned()
                    };
                    ensure!(names.insert(full.clone()), "duplicate tool name");
                    let fields = tool.as_object_mut().context("invalid tool")?;
                    fields.insert("name".into(), Value::String(full));
                    if fields.get("inputSchema").is_none_or(Value::is_null) {
                        fields.insert(
                            "inputSchema".into(),
                            json!({"type":"object","properties":{}}),
                        );
                    }
                    limits.charge(&tool)?;
                    if purpose == Purpose::Catalog {
                        tools.push(Definition {
                            server: name.to_owned(),
                            spec: tool,
                        });
                    }
                }
                let cursor = match reply.get("nextCursor") {
                    None | Some(Value::Null) => "",
                    Some(value) => value.as_str().context("invalid cursor")?,
                };
                if cursor.is_empty() {
                    Arc::make_mut(card).listed(std::mem::take(&mut summary));
                    return Ok(ControlFlow::Break(card.clone()));
                }
                ensure!(
                    cursor.len() <= 4096 && cursors.len() < 64 && cursors.insert(cursor.to_owned()),
                    "invalid cursor"
                );
                Ok(ControlFlow::Continue(json!({"cursor":cursor})))
            })
            .await?;
        Ok((
            name,
            Listing {
                tools,
                generation,
                card,
            },
        ))
    }

    async fn collect<'a>(
        &self,
        mut servers: impl Iterator<Item = (&'a String, &'a Config)>,
        purpose: Purpose,
        mut completed: impl FnMut(&'a str, Listing),
    ) -> Result<()> {
        let limits = Limits::default();
        let deadline = Instant::now()
            + match purpose {
                Purpose::Guidance => Duration::from_secs(5),
                Purpose::Catalog if self.hub => LIST_WAIT,
                Purpose::Catalog => Duration::from_secs(120),
            };
        let mut pending = FuturesUnordered::new();
        while Instant::now() < deadline {
            while pending.len() < PARALLEL {
                let Some((name, cfg)) = servers.next() else {
                    break;
                };
                pending.push(self.list_server(name, cfg, &limits, purpose));
            }
            let Ok(Some(result)) = timeout_at(deadline, pending.next()).await else {
                break;
            };
            if let Err(error) = limits.check() {
                if purpose == Purpose::Guidance {
                    break;
                }
                return Err(error);
            }
            match result {
                Ok((name, listing)) => completed(name, listing),
                Err(error) if !self.hub => return Err(error),
                Err(_) => (),
            }
        }
        Ok(())
    }

    pub(super) async fn describe(&self) -> Result<String> {
        let mut cards = BTreeMap::new();
        let mut missing = Vec::new();
        for (name, cfg) in &self.servers {
            if let Some(card) = self.card(name, cfg) {
                cards.insert(name.as_str(), card);
            } else {
                missing.push((name, cfg));
            }
        }
        self.collect(missing.into_iter(), Purpose::Guidance, |name, listing| {
            cards.insert(name, listing.card);
        })
        .await?;
        let text = about::instructions(self.servers.keys(), &cards, self.on_demand);
        self.validate_visible(self.servers.keys().map(String::as_str))
            .await?;
        Ok(text)
    }

    pub(super) async fn discover(&self) -> Result<(Vec<Definition>, Generations)> {
        let mut completed = BTreeMap::new();
        self.collect(self.servers.iter(), Purpose::Catalog, |name, listing| {
            completed.insert(name, (listing.tools, listing.generation));
        })
        .await?;
        ensure!(
            self.servers.is_empty() || !completed.is_empty(),
            "no MCP server available"
        );
        self.validate_visible(completed.keys().copied()).await?;
        let mut tools = Vec::with_capacity(completed.values().map(|(tools, _)| tools.len()).sum());
        let mut generations = Vec::new();
        for (entries, generation) in completed.into_values() {
            tools.extend(entries);
            generations.push(generation);
        }
        let mut names = BTreeSet::new();
        ensure!(
            tools
                .iter()
                .all(|t| names.insert(t.spec["name"].as_str().unwrap())),
            "ambiguous tool name"
        );
        if generations.len() != self.servers.len() {
            generations.clear();
        }
        Ok((tools, generations))
    }

    // A key can change while another server is slow. Revalidate before
    // exposing any names, schemas or descriptions from completed pages.
    async fn validate_visible<'a>(&self, names: impl Iterator<Item = &'a str>) -> Result<()> {
        let dir = self.gw.root.clone();
        let access = self.access.clone();
        let scope = self.agent.map(str::to_owned);
        let versions = names
            .map(|name| Ok((name.to_owned(), self.servers[name].fingerprint()?)))
            .collect::<Result<Vec<_>>>()?;
        tokio::task::spawn_blocking(move || -> Result<()> {
            ensure!(
                super::settings(&dir).is_some() && access.current(&dir)?,
                "MCP authorization changed"
            );
            let live = library::LiveServers::read(&dir)?;
            ensure!(
                versions.iter().all(|(name, version)| live.permits(
                    name,
                    scope.as_deref(),
                    version
                )),
                "MCP catalog changed"
            );
            Ok(())
        })
        .await?
    }
}

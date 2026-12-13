//! A provider can describe the same web operation in a stream event, the
//! completed message and a cumulative usage counter. Keep the largest count.
use super::outcome::Reported;
use crate::{
    json::unsigned,
    translate::{ServerAction, ServerInput},
};
use nextjson::Value;
use std::collections::HashSet;

fn field<'a>(v: &'a Value, key: &str) -> &'a Value {
    v.get(key).unwrap_or(&Value::Null)
}
fn id(block: &Value) -> &str {
    field(block, "id").as_str().unwrap_or_default()
}
fn list<'a>(v: &'a Value, key: &str) -> &'a [Value] {
    field(v, key).as_array().map_or(&[], Vec::as_slice)
}

#[derive(Default)]
struct Counts {
    searches: u64,
    reads: u64,
}
impl Counts {
    fn add(&mut self, kind: ServerAction) {
        match kind {
            ServerAction::Search => self.searches += 1,
            ServerAction::Fetch => self.reads += 1,
        }
    }
    fn publish(&self, out: &mut Reported) {
        out.web_searches = out.web_searches.max(self.searches);
        out.page_reads = out.page_reads.max(self.reads);
    }
}

pub(super) fn snapshot(body: &Value, out: &mut Reported) {
    for v in [Some(body), body.get("message"), body.get("response")]
        .into_iter()
        .flatten()
    {
        if let Some(usage) = v.get("usage") {
            let server = field(usage, "server_tool_use");
            let count = |v: &Value, k: &str| v.get(k).and_then(unsigned).unwrap_or_default();
            out.web_searches = out
                .web_searches
                .max(count(server, "web_search_requests"))
                .max(count(usage, "magpie_searches"));
            out.page_reads = out.page_reads.max(count(server, "web_fetch_requests"));
        }
        for (key, classify) in [
            (
                "content",
                ServerAction::block as fn(&Value) -> Option<ServerAction>,
            ),
            ("output", ServerAction::response),
        ] {
            let mut counts = Counts::default();
            let mut seen = HashSet::new();
            for item in list(v, key) {
                if let Some(action) = classify(item) {
                    let id = id(item);
                    if id.is_empty() || seen.insert(id) {
                        counts.add(action);
                    }
                }
            }
            counts.publish(out);
        }
    }
}

#[derive(Default)]
pub(super) struct Tally {
    seen: HashSet<[u8; 16]>,
    pending: Option<(u64, ServerInput)>,
    streamed: Counts,
}

impl Tally {
    pub(super) fn pending(&self) -> bool {
        self.pending.is_some()
    }

    fn add(&mut self, id: &str, index: Option<u64>, kind: ServerAction) {
        // Do not retain unbounded upstream identifiers or query text.
        // Anonymous streamed calls can still be replayed at the same block
        // index. Use a distinct hash domain so an index cannot shadow an ID.
        use sha2::{Digest, Sha256};
        if self.seen.len() >= 1024 {return;}
        let digest = match (id,index) {
            ("", None)=>None,
            ("", Some(i))=>Some(Sha256::new().chain_update([0xff]).chain_update(i.to_le_bytes()).finalize()),
            (id,_)=>Some(Sha256::digest(id.as_bytes())),
        };
        if let Some(digest)=digest && !self.seen.insert(digest[..16].try_into().unwrap()) {
            return;
        }
        self.streamed.add(kind);
    }

    pub(super) fn event(&mut self, kind: &str, v: &Value, out: &mut Reported) {
        let index = || v.get("index").and_then(unsigned);
        match kind {
            "content_block_start" => {
                let block = field(v, "content_block");
                self.pending = index().zip(ServerInput::start(block));
                if self.pending.is_none()
                    && let Some(action) = ServerAction::block(block)
                {
                    self.add(id(block), index(), action);
                }
            }
            "content_block_delta" => {
                if let Some((i, input)) = &mut self.pending
                    && Some(*i) == index()
                    && input.push(field(v, "delta")).is_err()
                {
                    self.pending = None;
                }
            }
            "content_block_stop" => {
                if let Some((i, input)) = self.pending.take()
                    && Some(i) == index()
                    && let Some(action) = input.action()
                {
                    self.add(&input.id, Some(i), action);
                }
            }
            "response.output_item.done" => {
                let item = field(v, "item");
                if let Some(action) = ServerAction::response(item) {
                    self.add(id(item), v.get("output_index").and_then(unsigned), action);
                }
            }
            _ => (),
        }
        if let Some(card) = v.get("magpie_search")
            && (field(card, "query")
                .as_str()
                .is_some_and(|q| !q.trim().is_empty())
                || list(card, "hits")
                    .iter()
                    .any(|h| field(h, "url").as_str().is_some_and(|s| !s.is_empty())))
        {
            self.add(id(card), None, ServerAction::Search);
        }
        self.streamed.publish(out);
    }
}

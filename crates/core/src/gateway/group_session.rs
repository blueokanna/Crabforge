//! A client addresses a group by name. Store the leaf that actually answered,
//! since model and group indexes can both change on a catalog refresh.
use super::{Caller, Gateway, Target, rules::Facts};
use crate::{config::GroupAffinity, quota::Recent, subscription_plugins::CacheActivity};
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, VecDeque},
    sync::{Arc, Mutex, Weak},
    time::Duration,
};
use tokio::time::Instant;

type Key = [u8; 32];
const LIMIT: usize = 1024;
const RECENT: Duration = Duration::from_secs(30 * 60);

struct Binding {
    attempt: u64,
    key: Key,
    group: String,
    provider: String,
    model: String,
    account: Option<Weak<Recent>>,
    turn: Option<Key>,
    at: Instant,
    cache: Arc<CacheActivity>,
}

#[derive(Default)]
pub(super) struct Sessions {
    bindings: VecDeque<Binding>,
    selecting: BTreeMap<Key, Weak<()>>,
}

pub(super) struct Selection {
    sessions: Arc<Mutex<Sessions>>,
    key: Key,
    group: String,
    pub policy: GroupAffinity,
    pub session: String,
    turn: Option<Key>,
    pub preferred: Option<(usize, usize)>,
    pub account: Option<Weak<Recent>>,
    pub loads: BTreeMap<(usize, usize), usize>,
    _reservation: Option<Arc<()>>,
}

impl Gateway {
    pub(super) fn group_session(
        &self,
        group: &str,
        caller: &Caller<'_>,
        facts: Option<&Facts>,
    ) -> Result<Option<Arc<Selection>>, &'static str> {
        let Some((name, session)) = group.strip_prefix("group/").zip(caller.affinity()) else {
            return Ok(None);
        };
        let Some(&policy) = self.config.group_affinity.get(name) else {
            return Ok(None);
        };
        let key: Key = Sha256::new()
            .chain_update(group)
            .chain_update([0])
            .chain_update(caller.agent.as_deref().unwrap_or_default())
            .chain_update([0])
            .chain_update(session)
            .finalize()
            .into();
        let mut state = self
            .group_sessions
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let now = Instant::now();
        while state.bindings.front().is_some_and(|b| now - b.at >= RECENT) {
            state.bindings.pop_front();
        }
        let strict = policy == GroupAffinity::Strict;
        let reservation = if strict {
            state.selecting.retain(|_, v| v.strong_count() != 0);
            if state.selecting.contains_key(&key) {
                return Err("another request is selecting this session's route");
            }
            let guard = Arc::new(());
            state.selecting.insert(key, Arc::downgrade(&guard));
            Some(guard)
        } else {
            None
        };
        let turn = facts.and_then(Facts::affinity_turn);
        let continued = facts.is_some_and(Facts::continued) && turn.is_some();
        let previous =
            state
                .bindings
                .iter()
                .rev()
                .find(|b| b.key == key)
                .filter(|b| match policy {
                    GroupAffinity::Off => false,
                    GroupAffinity::Turn => continued && b.turn == turn,
                    GroupAffinity::Auto => {
                        (continued && b.turn == turn)
                            || (now - b.at < Duration::from_secs(300) && b.cache.cacheable())
                    }
                    GroupAffinity::Session | GroupAffinity::Strict => true,
                });
        let target = |binding: &Binding| {
            let id = format!("{}/{}", binding.provider, binding.model);
            let super::Route::Model(t) = self
                .routes
                .get(&id)
                .or_else(|| self.routes.get(&self.config.renamed_model(&id)?))?
            else {
                return None;
            };
            let p = &self.config.providers[t.provider];
            (p.id == binding.provider && p.original_id(&p.models[t.model]) == binding.model)
                .then_some((t.provider, t.model))
        };
        let preferred = previous.and_then(target);
        if strict && previous.is_some() && preferred.is_none() {
            return Err("the session's route is no longer available");
        }
        let mut loads = BTreeMap::new();
        if preferred.is_none()
            && matches!(policy, GroupAffinity::Session | GroupAffinity::Strict)
            && matches!(
                caller
                    .access
                    .routing
                    .quota(self.config.group_quota.get(name)),
                Some(
                    crate::config::QuotaStrategy::Smart
                        | crate::config::QuotaStrategy::Usage
                        | crate::config::QuotaStrategy::Pace
                )
            )
        {
            for id in state
                .bindings
                .iter()
                .filter(|b| b.group == group)
                .filter_map(target)
            {
                *loads.entry(id).or_default() += 1;
            }
        }
        Ok(Some(Arc::new(Selection {
            sessions: self.group_sessions.clone(),
            key,
            group: group.to_owned(),
            policy,
            session: hex::encode(key),
            turn,
            preferred,
            loads,
            account: previous.and_then(|b| b.account.clone()),
            _reservation: reservation,
        })))
    }
}

impl Selection {
    pub fn pinned(&self) -> bool {
        self.policy == GroupAffinity::Strict && self.preferred.is_some()
    }

    pub fn allows(&self, target: Target) -> bool {
        !self.pinned() || self.preferred == Some((target.provider, target.model))
    }

    pub fn answered(
        &self,
        attempt: u64,
        provider: String,
        model: String,
        cache: Arc<CacheActivity>,
        account: Option<Weak<Recent>>,
    ) {
        if self.policy == GroupAffinity::Off {
            return;
        }
        let mut state = self.sessions.lock().unwrap_or_else(|e| e.into_inner());
        if state
            .bindings
            .iter()
            .any(|b| b.key == self.key && b.attempt > attempt)
        {
            return;
        }
        state.bindings.retain(|b| b.key != self.key);
        if state.bindings.len() >= LIMIT {
            state.bindings.pop_front();
        }
        state.bindings.push_back(Binding {
            attempt,
            key: self.key,
            group: self.group.clone(),
            provider,
            model,
            account,
            turn: self.turn,
            at: Instant::now(),
            cache,
        });
    }
}

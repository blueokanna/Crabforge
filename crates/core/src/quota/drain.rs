//! A drain choice is a preference among eligible routes. It never authorizes a call.
use super::Recent;
use sha2::{Digest, Sha256};
use std::{
    collections::BTreeMap,
    sync::{Arc, Mutex, OnceLock, Weak},
};

const LIMIT: usize = 1024;
type Key = [u8; 32];

/// Resume the circular list at the retained choice. If exhausted, continue
/// from there, wrapping to the beginning only after trying its successors.
pub(crate) fn order<T>(items: &mut [T], retained: impl Fn(&T) -> bool, spent: impl Fn(&T) -> bool) {
    let start = items.iter().position(retained).unwrap_or(0);
    items.rotate_left(start);
    if let Some(next) = items.iter().position(|item| !spent(item)) {
        items.rotate_left(next);
    }
}

#[derive(Default)]
pub(crate) struct Choices(Mutex<BTreeMap<Key, (u64, Option<Pick>)>>);

#[derive(Clone)]
pub(crate) struct Pick {
    route: String,
    account: Option<Weak<Recent>>,
    pub credential: Option<String>,
}

impl Pick {
    pub fn matches(&self, provider: &str, model: &str) -> bool {
        self.route
            .strip_prefix(provider)
            .and_then(|s| s.strip_prefix('/'))
            == Some(model)
    }

    pub fn account(&self) -> Option<&Weak<Recent>> {
        self.account.as_ref()
    }
}

fn key(policy: Key, scope: &str) -> Key {
    Sha256::new()
        .chain_update(policy)
        .chain_update(scope)
        .finalize()
        .into()
}

impl Choices {
    pub fn current(&self, policy: Key, scope: &str) -> Option<Pick> {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&key(policy, scope))?
            .1
            .clone()
    }
}

pub(crate) struct Turn {
    choices: Arc<Choices>,
    key: Key,
    id: u64,
    route: String,
    pub account: OnceLock<Weak<Recent>>,
    pub credential: OnceLock<String>,
}

impl Turn {
    pub fn new(
        choices: &Arc<Choices>,
        policy: Key,
        group: Option<&str>,
        id: u64,
        provider: &str,
        model: &str,
    ) -> Self {
        let route = format!("{provider}/{model}");
        Self {
            choices: choices.clone(),
            key: key(policy, group.unwrap_or(&route)),
            route,
            id,
            account: OnceLock::new(),
            credential: OnceLock::new(),
        }
    }

    pub fn finish(self, success: bool) {
        let mut choices = self.choices.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((id, pick)) = choices.get(&self.key) {
            if self.id < *id || (!success && pick.as_ref().is_some_and(|p| p.route != self.route)) {
                return;
            }
        } else if choices.len() >= LIMIT
            && let Some(oldest) = choices
                .iter()
                .min_by_key(|(_, (id, _))| id)
                .map(|(k, _)| *k)
        {
            choices.remove(&oldest);
        }
        // Keep the sequence even on failure so an earlier, slower stream cannot undo it.
        choices.insert(
            self.key,
            (
                self.id,
                success.then(|| Pick {
                    route: self.route,
                    account: self.account.into_inner(),
                    credential: self.credential.into_inner(),
                }),
            ),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn circular_progression_keeps_a_live_pick_and_skips_spent_successors() {
        let mut routes = ['a', 'b', 'c', 'd'];
        order(&mut routes, |id| *id == 'c', |id| *id == 'b');
        assert_eq!(routes, ['c', 'd', 'a', 'b']);
        order(&mut routes, |id| *id == 'c', |id| matches!(*id, 'c' | 'd'));
        assert_eq!(routes, ['a', 'b', 'c', 'd']);
        order(&mut routes, |id| *id == 'd', |_| true);
        assert_eq!(routes, ['d', 'a', 'b', 'c']);
        order(&mut routes, |_| false, |id| *id == 'd');
        assert_eq!(routes, ['a', 'b', 'c', 'd']);
    }

    #[test]
    fn late_success_cannot_resurrect_a_failed_choice_or_cross_an_access_policy() {
        let choices = Arc::new(Choices::default());
        let turn = |i| Turn::new(&choices, [1; 32], Some("group/review"), i, "p", "m");
        turn(1).finish(true);
        assert!(
            choices
                .current([1; 32], "group/review")
                .unwrap()
                .matches("p", "m")
        );
        assert!(choices.current([2; 32], "group/review").is_none());
        turn(3).finish(false);
        turn(2).finish(true);
        assert!(choices.current([1; 32], "group/review").is_none());
    }
}

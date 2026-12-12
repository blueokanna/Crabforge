use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

// A key overriding the group must not advance the group's own cursor. Bound
// both the number of remembered cursors and the weighted score vectors.
#[derive(Default)]
pub(super) struct KeyRounds {
    recent: VecDeque<([u8; 32], Arc<Round>)>,
    scores: usize,
}

impl super::Gateway {
    pub(super) fn key_round(&self, name: &str, policy: [u8; 32], weighted: bool) -> Arc<Round> {
        let members = &self.config.groups[name];
        let weights = self
            .config
            .group_weights
            .get(name)
            .or_else(|| self.config.group_last_weights.get(name));
        let weight = |id: &String| weights.and_then(|map| map.get(id)).copied().unwrap_or(1);
        let mut hash = Sha256::new()
            .chain_update(policy)
            .chain_update(name)
            .chain_update([0]);
        for member in members {
            hash.update(member);
            hash.update([0]);
            if weighted {
                hash.update(weight(member).to_le_bytes());
            }
        }
        let key: [u8; 32] = hash.finalize().into();
        let mut cache = self.key_rounds.lock().unwrap_or_else(|p| p.into_inner());
        let round = if let Some(i) = cache.recent.iter().position(|(id, _)| *id == key) {
            cache.recent.remove(i).unwrap().1
        } else {
            let round = if weighted {
                Round::weighted(members.iter().map(weight).collect())
            } else {
                Round::Rotate(Default::default())
            };
            cache.scores += round.size();
            while (cache.recent.len() >= 256 || cache.scores > 32768)
                && let Some((_, old)) = cache.recent.pop_front()
            {
                cache.scores -= old.size();
            }
            Arc::new(round)
        };
        cache.recent.push_back((key, round.clone()));
        round
    }
}

pub(super) enum Round {
    Rotate(AtomicUsize),
    Weighted {
        weights: Vec<u32>,
        scores: Mutex<Vec<i64>>,
    },
}

impl Round {
    fn size(&self) -> usize {
        match self {
            Self::Rotate(_) => 0,
            Self::Weighted { weights, .. } => weights.len(),
        }
    }

    pub(super) fn weighted(weights: Vec<u32>) -> Self {
        Self::Weighted {
            scores: Mutex::new(vec![0; weights.len()]),
            weights,
        }
    }

    pub(super) fn order<T>(&self, eligible: &mut [(usize, T)]) {
        if eligible.is_empty() {
            return;
        }
        match self {
            Self::Rotate(turn) => {
                let first = turn.fetch_add(1, Ordering::Relaxed) % eligible.len();
                eligible.rotate_left(first);
            }
            Self::Weighted { weights, scores } => {
                let mut scores = scores.lock().expect("group routing lock");
                let mut best = 0;
                let mut total = 0;
                for (position, (index, _)) in eligible.iter().enumerate() {
                    let weight = i64::from(weights[*index]);
                    scores[*index] += weight;
                    total += weight;
                    if scores[*index] > scores[eligible[best].0] {
                        best = position;
                    }
                }
                scores[eligible[best].0] -= total;
                // Move the winner to the front and preserve listed fallback order.
                eligible[..=best].rotate_right(1);
            }
        }
    }
}

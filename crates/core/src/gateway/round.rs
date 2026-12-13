use sha2::{Digest, Sha256};
use std::collections::VecDeque;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

const MAX_SCORES: usize = 32_768;

// Member order and effective weights are immutable for the life of a
// gateway snapshot. Share them across callers and hash them just once.
pub(super) struct Layout {
    order: [u8; 32],
    weighted: [u8; 32],
    weights: Arc<[u32]>,
}

// A key overriding the group must not advance the group's own cursor. Bound
// both the number of remembered cursors and the weighted score vectors.
#[derive(Default)]
pub(super) struct KeyRounds {
    recent: VecDeque<([u8; 32], Arc<Cursor>)>,
    scores: usize,
}

impl super::Gateway {
    pub(super) fn key_round(&self, index: usize, policy: [u8; 32], weighted: bool) -> Round {
        let layout = self.round_layouts[index].get_or_init(|| {
            let id = &self.group_ids[index];
            let name = &id["group/".len()..];
            let members = &self.config.groups[name];
            let mut hash = Sha256::new().chain_update(id).chain_update([0]);
            for member in members {
                hash.update(member);
                hash.update([0]);
            }
            let order = hash.finalize_reset().into();
            let weights = if let Some(weights) = self.rounds.get(id).and_then(|r| r.weights.clone())
            {
                weights
            } else {
                let last = self.config.group_last_weights.get(name);
                members
                    .iter()
                    .map(|m| last.and_then(|map| map.get(m)).copied().unwrap_or(1))
                    .collect()
            };
            hash.update(order);
            for w in weights.iter() {
                hash.update(w.to_le_bytes());
            }
            Box::new(Layout {
                order,
                weighted: hash.finalize().into(),
                weights,
            })
        });
        let hash = if weighted {
            layout.weighted
        } else {
            layout.order
        };
        let key = Sha256::new()
            .chain_update(policy)
            .chain_update(hash)
            .finalize()
            .into();
        self.key_rounds
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .get(key, weighted.then(|| layout.weights.clone()))
    }
}

impl KeyRounds {
    fn get(&mut self, key: [u8; 32], weights: Option<Arc<[u32]>>) -> Round {
        let cursor = if let Some(i) = self.recent.iter().position(|(id, _)| *id == key) {
            self.recent.remove(i).unwrap().1
        } else {
            let cursor = match &weights {
                None => Cursor::Rotate(Default::default()),
                Some(w) if w.len() > MAX_SCORES => Cursor::Interleaved(Default::default()),
                Some(w) => Cursor::smooth(w.len()),
            };
            self.scores += cursor.size();
            while (self.recent.len() >= 256 || self.scores > MAX_SCORES)
                && let Some((_, old)) = self.recent.pop_front()
            {
                self.scores -= old.size();
            }
            Arc::new(cursor)
        };
        self.recent.push_back((key, cursor.clone()));
        Round { cursor, weights }
    }
}

enum Cursor {
    Rotate(AtomicUsize),
    Smooth(Mutex<Vec<i64>>, usize),
    Interleaved(Mutex<(usize, u32)>),
}

impl Cursor {
    fn smooth(len: usize) -> Self {
        Self::Smooth(Mutex::new(vec![0; len]), len)
    }

    fn size(&self) -> usize {
        match self {
            Self::Smooth(_, len) => *len,
            _ => 0,
        }
    }
}

#[derive(Clone)]
pub(super) struct Round {
    cursor: Arc<Cursor>,
    weights: Option<Arc<[u32]>>,
}

impl Round {
    pub(super) fn rotate() -> Self {
        Self {
            cursor: Arc::new(Cursor::Rotate(Default::default())),
            weights: None,
        }
    }

    pub(super) fn weighted(weights: Arc<[u32]>) -> Self {
        Self {
            cursor: Arc::new(Cursor::smooth(weights.len())),
            weights: Some(weights),
        }
    }

    pub(super) fn order<T>(&self, eligible: &mut [(usize, T)]) {
        if eligible.is_empty() {
            return;
        }
        match self.cursor.as_ref() {
            Cursor::Rotate(turn) => {
                let first = turn.fetch_add(1, Ordering::Relaxed) % eligible.len();
                eligible.rotate_left(first);
            }
            Cursor::Smooth(scores, _) => {
                let weights = self.weights.as_ref().expect("weighted group");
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
            Cursor::Interleaved(cursor) => {
                // A single very large dynamic group can exceed the entire
                // score budget. Give each member one turn per pass up to its
                // weight, keeping only the pass and the next position per key.
                let weights = self.weights.as_ref().expect("weighted group");
                let mut state = cursor.lock().expect("group routing lock");
                let (next, mut pass) = *state;
                let first = |start, pass| {
                    eligible
                        .iter()
                        .enumerate()
                        .skip(start)
                        .find_map(|(pos, (i, _))| (weights[*i] > pass).then_some(pos))
                };
                let best = first(next, pass).unwrap_or_else(|| {
                    pass += 1;
                    first(0, pass).unwrap_or_else(|| {
                        pass = 0;
                        0
                    })
                });
                *state = (best + 1, pass);
                drop(state);
                eligible[..=best].rotate_right(1);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn oversized_groups_keep_proportions_without_evicting_other_keys() {
        let mut cache = KeyRounds::default();
        let small: Arc<[u32]> = vec![1, 1].into();
        let mut pair = [(0, ()), (1, ())];
        cache.get([1; 32], Some(small.clone())).order(&mut pair);
        let mut weights = vec![1; MAX_SCORES + 1];
        weights[MAX_SCORES] = 3;
        weights[2] = 2;
        let weights: Arc<[_]> = weights.into();
        let mut choices = Vec::new();
        for _ in 0..12 {
            let mut eligible = [(0, ()), (2, ()), (MAX_SCORES, ())];
            cache
                .get([2; 32], Some(weights.clone()))
                .order(&mut eligible);
            assert!(eligible[1].0 < eligible[2].0);
            choices.push(eligible[0].0);
        }
        assert_eq!(
            choices,
            [0, 2, MAX_SCORES, 2, MAX_SCORES, MAX_SCORES].repeat(2)
        );
        assert_eq!(cache.scores, 2);
        cache.get([1; 32], Some(small)).order(&mut pair);
        assert_eq!(pair[0].0, 1);
        let mut only = [(0, ())];
        cache.get([2; 32], Some(weights)).order(&mut only);
        assert_eq!(only[0].0, 0);
    }
}

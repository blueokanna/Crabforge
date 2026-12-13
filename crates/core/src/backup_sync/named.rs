//! Three-way merge for named collections. Each destination keeps only a
//! digest of the last agreed value, including the order of any arrays.
use super::*;
use std::collections::{BTreeMap, BTreeSet};

pub(crate) type Baseline = BTreeMap<String, String>;

pub(crate) fn fingerprint<T: NsonSerialize>(items: &BTreeMap<String, T>) -> Result<Baseline> {
    items
        .iter()
        .map(|(name, item)| {
            let bytes = nextjson::to_vec(item).map_err(anyhow::Error::msg)?;
            Ok((name.clone(), hex::encode(Sha256::digest(bytes))))
        })
        .collect()
}

pub(crate) fn baseline(path: &Path, limit: usize) -> Result<Baseline> {
    let bytes = match config::read_limited(path, limit) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == ErrorKind::NotFound => return Ok(Baseline::new()),
        Err(e) => return Err(e.into()),
    };
    let base: Baseline = nextjson::from_slice(&bytes).map_err(anyhow::Error::msg)?;
    ensure!(
        base.values()
            .all(|s| s.len() == 64 && s.bytes().all(|c| c.is_ascii_hexdigit())),
        "invalid sync baseline"
    );
    Ok(base)
}

pub(crate) fn merge<T: Clone + NsonSerialize>(
    local: &BTreeMap<String, T>,
    remote: &BTreeMap<String, T>,
    base: &Baseline,
    kind: &str,
) -> Result<BTreeMap<String, T>> {
    merge_if(local, remote, base, kind, |_, _, _| true)
}

/// Filter before resolving conflicts. A protected destination can decline
/// an incoming change while its own edits can still flow the other way.
pub(crate) fn merge_if<T: Clone + NsonSerialize>(
    local: &BTreeMap<String, T>,
    remote: &BTreeMap<String, T>,
    base: &Baseline,
    kind: &str,
    mut allowed: impl FnMut(&str, bool, bool) -> bool,
) -> Result<BTreeMap<String, T>> {
    let left = fingerprint(local)?;
    let right = fingerprint(remote)?;
    let mut merged = BTreeMap::new();
    for name in left.keys().chain(right.keys()).collect::<BTreeSet<_>>() {
        let l = left.get(name);
        let r = right.get(name);
        let prev = base.get(name);
        if l != r && !allowed(name, l != prev, r != prev) {
            continue;
        }
        let chosen = if l == r || r == prev {
            local.get(name)
        } else {
            ensure!(l == prev, "both copies changed {kind} {name}");
            remote.get(name)
        };
        if let Some(item) = chosen {
            merged.insert(name.clone(), item.clone());
        }
    }
    Ok(merged)
}

pub(crate) fn changed<'a, T: PartialEq>(
    before: &'a BTreeMap<String, T>,
    after: &'a BTreeMap<String, T>,
) -> BTreeSet<&'a String> {
    before
        .keys()
        .chain(after.keys())
        .filter(|name| before.get(*name) != after.get(*name))
        .collect()
}

//! Logs arrive newest first. Keep recent identities in memory, and consult
//! older batches only for matches and errors. Never write IDs, paths or messages.
use anyhow::{Result, ensure};
use std::{
    collections::HashSet,
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
};

type Digest = [u8; 16];
const BLOCK: usize = 4096;
const BATCH: usize = 32_768;
const BLOCKS: usize = BATCH * size_of::<Digest>() / BLOCK;
const _: () = assert!(BLOCKS * BLOCK == BATCH * size_of::<Digest>());

#[derive(Default)]
pub(super) struct Seen {
    recent: HashSet<Digest>,
    earlier: Option<File>,
    batches: u64,
}

impl Seen {
    pub(super) fn record(&mut self, key: Digest) -> Result<bool> {
        if self.recent.len() == BATCH {
            if self.recent.contains(&key) {
                return Ok(false);
            }
            let file = match &mut self.earlier {
                Some(file) => file,
                None => self.earlier.insert(tempfile::tempfile()?),
            };
            let mut batch: Vec<_> = self.recent.drain().collect();
            batch.sort_unstable();
            file.seek(SeekFrom::End(0))?;
            file.write_all(batch.as_flattened())?;
            self.batches += 1;
        }
        Ok(self.recent.insert(key))
    }

    // Do not check the current batch here: it includes the candidate itself.
    // Each earlier batch is sorted independently and occupies whole blocks.
    pub(super) fn newest(&mut self, key: &Digest, active: &dyn Fn() -> bool) -> Result<bool> {
        let Some(file) = &mut self.earlier else {
            return Ok(true);
        };
        let mut buf = [0; BLOCK];
        for batch in 0..self.batches {
            let mut low = batch * BLOCKS as u64;
            let mut high = low + BLOCKS as u64;
            while low < high {
                ensure!(active(), "session scan cancelled");
                let mid = low.midpoint(high);
                file.seek(SeekFrom::Start(mid * BLOCK as u64))?;
                file.read_exact(&mut buf)?;
                let (keys, _) = buf.as_chunks::<16>();
                if key < &keys[0] {
                    high = mid;
                } else if key > &keys[keys.len() - 1] {
                    low = mid + 1;
                } else if keys.binary_search(key).is_ok() {
                    return Ok(false);
                } else {
                    break;
                }
            }
        }
        Ok(true)
    }
}

#[test]
fn only_the_newest_copy_can_match_across_batches() -> Result<()> {
    let mut seen = Seen::default();
    let key = |i: usize| ((2 * i) as u128).to_be_bytes();
    for i in 0..BATCH {
        assert!(seen.record(key(i))?);
    }
    assert!(!seen.record(key(0))?);
    assert!(seen.earlier.is_none());
    for i in BATCH..2 * BATCH {
        assert!(seen.record(key(i))?);
    }
    // Looking up a candidate moves the file cursor before the next spill.
    assert!(!seen.newest(&key(0), &|| true)?);
    assert!(seen.record(key(2 * BATCH))?);
    for i in [0, 255, 256, BATCH - 1, BATCH, BATCH + 1, 2 * BATCH - 1] {
        assert!(seen.record(key(i))?);
        assert!(!seen.newest(&key(i), &|| true)?);
        assert!(!seen.record(key(i))?);
        let gap = (2 * i as u128 + 1).to_be_bytes();
        assert!(seen.newest(&gap, &|| true)?);
    }
    assert!(seen.newest(&key(2 * BATCH), &|| true)?);
    assert!(seen.newest(&key(0), &|| false).is_err());
    Ok(())
}

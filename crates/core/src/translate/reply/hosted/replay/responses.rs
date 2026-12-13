//! Responses repeats a call across several events and the final snapshot.
//! Only matching copies may initiate an external query. Keep digests instead
//! of retaining another copy of each arguments string until completion.
use super::*;
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;

type Fingerprint = [u8; 32];

#[derive(Default)]
pub(super) struct Calls(BTreeMap<u64, Item>);

#[derive(Default)]
struct Item {
    function: Option<bool>,
    id: Option<Fingerprint>,
    call_id: Option<Fingerprint>,
    name: Option<Fingerprint>,
    arguments: Option<Fingerprint>,
    deltas: Option<Sha256>,
    added: bool,
    done: bool,
}

fn agree<T: PartialEq>(slot: &mut Option<T>, value: T) -> Result<()> {
    ensure!(
        slot.as_ref().is_none_or(|v| v == &value),
        "Conflicting function snapshots"
    );
    *slot = Some(value);
    Ok(())
}

fn fingerprint(value: &Value) -> Result<Fingerprint> {
    Ok(Sha256::digest(value.as_str().context("Invalid function field")?).into())
}

impl Item {
    fn arguments(&mut self, args: &Value) -> Result<()> {
        if let Some(deltas) = self.deltas.take() {
            agree(&mut self.arguments, deltas.finalize().into())?;
        }
        agree(&mut self.arguments, fingerprint(args)?)
    }

    fn snapshot(&mut self, item: &Value, complete: bool) -> Result<()> {
        let function = text(item, "type")? == "function_call";
        agree(&mut self.function, function)?;
        if !function {
            return Ok(());
        }
        ensure!(
            field(item, "namespace").is_null(),
            "Unexpected function namespace"
        );
        if let Some(id) = item.get("id") {
            agree(&mut self.id, fingerprint(id)?)?;
        }
        for (key, slot) in [("call_id", &mut self.call_id), ("name", &mut self.name)] {
            if complete || item.get(key).is_some() {
                agree(slot, fingerprint(field(item, key))?)?;
            }
        }
        if complete {
            ensure!(
                item.get("status")
                    .is_none_or(|v| v.as_str() == Some("completed")),
                "Incomplete function"
            );
            self.arguments(field(item, "arguments"))?;
        } else if let Some(args) = item.get("arguments").filter(|v| v.as_str() != Some("")) {
            self.deltas = Some(
                Sha256::new().chain_update(args.as_str().context("Invalid initial arguments")?),
            );
        }
        Ok(())
    }
}

impl Calls {
    pub(super) fn frame(&mut self, event: &str, frame: &Value) -> Result<()> {
        let Some(index) = frame.get("output_index") else {
            ensure!(
                !event.starts_with("response.function_call_arguments.")
                    && !event.starts_with("response.output_item."),
                "Missing output index"
            );
            return Ok(());
        };
        let index = crate::json::unsigned(index).context("Invalid output index")?;
        ensure!(
            self.0.len() < 1024 || self.0.contains_key(&index),
            "Too many output items"
        );
        let item = self.0.entry(index).or_default();
        match event {
            "response.output_item.added" => {
                ensure!(
                    !item.added && !item.done && item.function != Some(true),
                    "Repeated or late output item"
                );
                item.added = true;
                item.snapshot(field(frame, "item"), false)?;
            }
            "response.output_item.done" => {
                ensure!(!item.done, "Duplicate output item completion");
                item.done = true;
                item.snapshot(field(frame, "item"), true)?;
            }
            "response.function_call_arguments.delta" | "response.function_call_arguments.done" => {
                ensure!(
                    !item.done && item.arguments.is_none(),
                    "Function arguments already complete"
                );
                agree(&mut item.function, true)?;
                if let Some(id) = frame.get("item_id") {
                    agree(&mut item.id, fingerprint(id)?)?;
                }
                if let Some(name) = frame.get("name") {
                    agree(&mut item.name, fingerprint(name)?)?;
                }
                if event.ends_with(".delta") {
                    item.deltas
                        .get_or_insert_default()
                        .update(text(frame, "delta")?);
                } else {
                    item.arguments(field(frame, "arguments"))?;
                }
            }
            _ => agree(&mut item.function, false)?,
        }
        Ok(())
    }

    pub(super) fn finish(&mut self, output: &[Value]) -> Result<()> {
        for (index, item) in output.iter().enumerate() {
            self.0
                .remove(&(index as u64))
                .unwrap_or_default()
                .snapshot(item, true)?;
        }
        ensure!(
            self.0.values().all(|item| item.function != Some(true)),
            "Missing final function call"
        );
        Ok(())
    }
}

use super::Value;
use anyhow::{Result, ensure};
use nextjson::{NsonDeserialize, NsonSerialize};
use std::{collections::BTreeSet, io::Write, path::Path};

const HISTORY: &str = "crabforge-omp-protocol.json";
pub(super) const AUTO: &str = "auto";
const CHAT: &str = "openai-completions";

#[derive(NsonSerialize, NsonDeserialize)]
pub(super) struct Preference {
    choice: String,
    generated: BTreeSet<String>,
    // An explicit choice supersedes the hand-written value present at that moment.
    // Keep it until the catalog replacement succeeds, including across a restart.
    replacing: Option<String>,
}

impl Preference {
    pub(super) fn load(home: &Path) -> Result<Self> {
        Ok(
            crate::client_setup::read_gateway_history(&home.join(HISTORY))?.unwrap_or_else(|| {
                Self {
                    choice: AUTO.to_owned(),
                    generated: BTreeSet::from([CHAT.to_owned()]),
                    replacing: None,
                }
            }),
        )
    }

    pub(super) fn effective<'a>(&'a self, file: Option<&'a str>) -> &'a str {
        file.filter(|api| {
            !api.is_empty()
                && !self.generated.contains(*api)
                && self.replacing.as_deref() != Some(*api)
        })
        .unwrap_or(&self.choice)
    }

    pub(super) fn select(&mut self, choice: &str, file: Option<&str>) -> Result<()> {
        ensure!(
            matches!(
                choice,
                AUTO | CHAT | "openai-responses" | "anthropic-messages" | "google-generative-ai"
            ),
            "unsupported Oh My Pi protocol {choice:?}"
        );
        self.choice = choice.to_owned();
        self.replacing = file.map(str::to_owned);
        self.generated
            .insert(if choice == AUTO { CHAT } else { choice }.to_owned());
        Ok(())
    }

    pub(super) fn applied(&mut self, home: &Path) -> Result<()> {
        if self.replacing.take().is_some() {
            self.persist(home)?;
        }
        Ok(())
    }

    pub(super) fn persist(&self, home: &Path) -> Result<()> {
        let mut tmp = tempfile::NamedTempFile::new_in(home)?;
        tmp.write_all(&nextjson::to_vec(self).map_err(anyhow::Error::msg)?)?;
        tmp.as_file().sync_all()?;
        tmp.persist(home.join(HISTORY))?;
        Ok(())
    }
}

pub(super) fn catalog_api(home: &Path) -> Result<Option<String>> {
    let Some((_, _, doc)) = super::read_catalog(home)? else {
        return Ok(None);
    };
    Ok(doc
        .get("providers")
        .and_then(|p| p.get("crabforge"))
        .and_then(|p| p.get("api"))
        .and_then(Value::as_str)
        .map(str::to_owned))
}

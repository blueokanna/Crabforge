//! Conditional block blob replacement using a container SAS or Shared Key.
use super::{Backend, Store, client, options, secret};
use anyhow::{Context, Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use http::header;
use percent_encoding::{percent_decode_str, utf8_percent_encode};
use ring::hmac;
use std::collections::BTreeSet;
use time::{OffsetDateTime, macros::format_description};
use ureq::RequestBuilder;
use url::Url;
use zeroize::Zeroizing;

const VERSION: &str = "2023-11-03";

pub(super) struct Container {
    pub(super) account: String,
    credential: Credential,
}

enum Credential {
    Sas(Zeroizing<String>),
    Key(Zeroizing<Vec<u8>>),
}

impl Credential {
    fn parse(value: &str, container: &Url) -> Result<Self> {
        let value = value.trim();
        ensure!(
            !value.is_empty()
                && value.len() <= 16384
                && value.bytes().all(|b| b.is_ascii_graphic()),
            "enter an Azure container SAS or storage account key"
        );
        let query = if value.contains("://") {
            let (address, query) = value.split_once('?').context("missing Azure SAS token")?;
            let address = Url::parse(address).context("invalid Azure SAS URL")?;
            ensure!(
                address.as_str().trim_end_matches('/') == container.as_str(),
                "the SAS URL must match the Azure endpoint and container"
            );
            query
        } else if value.contains('&') || value.starts_with('?') {
            value.strip_prefix('?').unwrap_or(value)
        } else {
            let key = Zeroizing::new(
                STANDARD
                    .decode(value)
                    .map_err(|_| anyhow::anyhow!("invalid Azure storage account key"))?,
            );
            ensure!(key.len() == 64, "invalid Azure storage account key");
            return Ok(Self::Key(key));
        };

        // Keep the exact escaping of the signed fields. Never allow a SAS to
        // change the operation, select a snapshot or target a different blob.
        let mut fields = BTreeSet::new();
        for field in query.split('&') {
            let (key, value) = field.split_once('=').context("invalid Azure SAS field")?;
            ensure!(
                matches!(
                    key,
                    "sv" | "sp"
                        | "st"
                        | "se"
                        | "sip"
                        | "spr"
                        | "si"
                        | "sr"
                        | "sig"
                        | "skoid"
                        | "sktid"
                        | "skt"
                        | "ske"
                        | "sks"
                        | "skv"
                        | "saoid"
                        | "suoid"
                        | "scid"
                        | "ses"
                        | "rscc"
                        | "rscd"
                        | "rsce"
                        | "rscl"
                        | "rsct"
                ) && fields.insert(key)
                    && !value.is_empty()
                    && valid_sas_value(value)
                    && (key != "sr" || value == "c"),
                "invalid Azure container SAS"
            );
        }
        ensure!(
            fields.contains("sv") && fields.contains("sr") && fields.contains("sig"),
            "missing Azure SAS version, container scope or signature"
        );
        Ok(Self::Sas(query.to_owned().into()))
    }
}

fn valid_sas_value(value: &str) -> bool {
    let mut bytes = value.bytes();
    while let Some(byte) = bytes.next() {
        match byte {
            b'%' => {
                if !bytes.next().is_some_and(|b| b.is_ascii_hexdigit())
                    || !bytes.next().is_some_and(|b| b.is_ascii_hexdigit())
                {
                    return false;
                }
            }
            b'-' | b'.' | b'_' | b'~' | b':' | b'/' | b'+' | b'=' | b',' => (),
            b if b.is_ascii_alphanumeric() => (),
            _ => return false,
        }
    }
    true
}

impl Container {
    pub(super) fn open(source: Url, password: &str) -> Result<Store> {
        let account = source.host_str().context("missing Azure storage account")?;
        let mut parts = source
            .path_segments()
            .context("invalid Azure container path")?;
        let container = parts.next().context("missing Azure container")?;
        let valid = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
        ensure!(
            source.port().is_none()
                && (3..=24).contains(&account.len())
                && account.bytes().all(valid)
                && (3..=63).contains(&container.len())
                && container
                    .split('-')
                    .all(|p| !p.is_empty() && p.bytes().all(valid)),
            "use azure://account/container with an optional folder"
        );
        let mut options = options(&source)?;
        let mut url = match options.remove("endpoint") {
            Some(endpoint) => Url::parse(&endpoint).context("invalid Azure Blob endpoint")?,
            None => Url::parse(&format!("https://{account}.blob.core.windows.net/"))?,
        };
        ensure!(options.is_empty(), "unsupported Azure backup option");
        let client = client(&url)?;
        let prefix = url.path().trim_end_matches('/');
        ensure!(
            match url.domain() {
                Some(host) => host.split('.').next() == Some(account) && prefix.is_empty(),
                None => prefix.strip_prefix('/') == Some(account),
            },
            "the Azure Blob endpoint must identify the selected storage account"
        );
        let mut path = format!("{prefix}/{container}");
        url.set_path(&path);
        let credential = Credential::parse(password, &url)?;
        let mut length = 0;
        for part in parts {
            let decoded = percent_decode_str(part)
                .decode_utf8()
                .context("Azure blob names must be UTF-8")?;
            ensure!(
                !decoded.contains(['/', '\\']) && !decoded.chars().any(char::is_control),
                "invalid Azure blob path"
            );
            length += 1 + decoded.chars().count();
            path.push('/');
            path.extend(utf8_percent_encode(&decoded, crate::aws::ENCODE));
        }
        ensure!(
            (2..=1025).contains(&length),
            "invalid Azure blob name length"
        );
        url.set_path(&path);
        Ok(Store {
            url,
            client,
            backend: Backend::Azure(Self {
                account: account.to_owned(),
                credential,
            }),
        })
    }

    pub(super) fn sign<T>(
        &self,
        request: RequestBuilder<T>,
        url: &Url,
        method: &str,
        length: usize,
    ) -> Result<RequestBuilder<T>> {
        let date = OffsetDateTime::now_utc().format(format_description!(
            "[weekday repr:short], [day] [month repr:short] [year] [hour]:[minute]:[second] GMT"
        ))?;
        let mut request = request
            .header("x-ms-date", &date)
            .header("x-ms-version", VERSION);
        if method == "PUT" {
            request = request.header("x-ms-blob-type", "BlockBlob");
        }
        let key = match &self.credential {
            Credential::Sas(query) => {
                let uri = Zeroizing::new(format!("{url}?{}", query.as_str()));
                return Ok(request.uri(uri.as_str()));
            }
            Credential::Key(key) => key,
        };
        // Azure signs twelve ordered fields followed by sorted x-ms-* headers
        // and the encoded resource path. Azurite includes the account twice.
        let headers = request.headers_ref().context("invalid Azure request")?;
        let mut canonical = format!("{method}\n\n\n");
        if length > 0 {
            canonical.push_str(&length.to_string());
        }
        canonical.push_str("\n\n");
        for field in [
            header::CONTENT_TYPE,
            header::DATE,
            header::IF_MODIFIED_SINCE,
            header::IF_MATCH,
            header::IF_NONE_MATCH,
            header::IF_UNMODIFIED_SINCE,
            header::RANGE,
        ] {
            if let Some(value) = headers.get(field) {
                canonical.push_str(value.to_str()?);
            }
            canonical.push('\n');
        }
        for field in ["x-ms-blob-type", "x-ms-date", "x-ms-version"] {
            if let Some(value) = headers.get(field) {
                canonical.push_str(field);
                canonical.push(':');
                canonical.push_str(value.to_str()?);
                canonical.push('\n');
            }
        }
        canonical.push('/');
        canonical.push_str(&self.account);
        canonical.push_str(url.path());
        let mac = hmac::sign(
            &hmac::Key::new(hmac::HMAC_SHA256, key),
            canonical.as_bytes(),
        );
        let auth = secret(
            format!(
                "SharedKey {}:{}",
                self.account,
                STANDARD.encode(mac.as_ref())
            )
            .into(),
        )?;
        Ok(request.header(header::AUTHORIZATION, auth))
    }
}

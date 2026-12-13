use anyhow::Result;
use courierust::courierust_http::{HeaderMap, HeaderValue};
use percent_encoding::{AsciiSet, NON_ALPHANUMERIC};
use ring::hmac;
use sha2::{Digest, Sha256};
use std::time::SystemTime;
use url::Url;
use zeroize::Zeroizing;

pub(crate) const ENCODE: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~');

pub(crate) struct Credentials {
    pub access: String,
    pub secret: Zeroizing<String>,
    pub token: Option<Zeroizing<String>>,
}

impl Credentials {
    // Bedrock signs a normalized, double-encoded path. S3 signs the exact
    // object path on the wire, including every slash and escape sequence.
    pub(crate) fn sign(
        &self,
        (region, service): (&str, &str),
        method: &str,
        url: &Url,
        (path, query): (&str, &str),
        payload_hash: &str,
        now: SystemTime,
    ) -> Result<HeaderMap> {
        let timestamp = crate::timestamps::from_system_time(now).format("%Y%m%dT%H%M%SZ")?;
        anyhow::ensure!(timestamp.len() == 16, "invalid AWS signing date");
        let date = &timestamp[..8];
        let scope = format!("{date}/{region}/{service}/aws4_request");
        let host = &url[url::Position::BeforeHost..url::Position::AfterPort];
        let mut fields = Zeroizing::new(format!("host:{host}\n"));
        let mut names = String::from("host");
        let mut headers = HeaderMap::new();
        if service == "s3" {
            headers.insert(
                "x-amz-content-sha256".into(),
                HeaderValue::from_bytes(payload_hash.as_bytes())?,
            );
            fields.push_str(&format!("x-amz-content-sha256:{payload_hash}\n"));
            names.push_str(";x-amz-content-sha256");
        }
        headers.insert(
            "x-amz-date".into(),
            HeaderValue::from_bytes(timestamp.as_bytes())?,
        );
        fields.push_str(&format!("x-amz-date:{timestamp}\n"));
        names.push_str(";x-amz-date");
        if let Some(token) = &self.token {
            let value = HeaderValue::from_bytes(token.as_bytes())?;

            headers.insert("x-amz-security-token".into(), value);
            fields.push_str("x-amz-security-token:");
            fields.push_str(&token.split_ascii_whitespace().collect::<Vec<_>>().join(" "));
            fields.push('\n');
            names.push_str(";x-amz-security-token");
        }
        let canonical = Zeroizing::new(format!(
            "{method}\n{path}\n{query}\n{}\n{names}\n{payload_hash}",
            fields.as_str()
        ));
        let hash = hex::encode(Sha256::digest(canonical.as_bytes()));
        let to_sign = format!("AWS4-HMAC-SHA256\n{timestamp}\n{scope}\n{hash}");
        let secret = Zeroizing::new(format!("AWS4{}", self.secret.as_str()));
        let mut key = hmac::Key::new(hmac::HMAC_SHA256, secret.as_bytes());
        for component in [date, region, service, "aws4_request"] {
            key = hmac::Key::new(
                hmac::HMAC_SHA256,
                hmac::sign(&key, component.as_bytes()).as_ref(),
            );
        }
        let mac = hex::encode(hmac::sign(&key, to_sign.as_bytes()).as_ref());
        let auth = HeaderValue::from_bytes(
            format!(
                "AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={names}, Signature={mac}",
                self.access
            )
            .as_bytes(),
        )?;

        headers.insert("authorization".into(), auth);
        Ok(headers)
    }
}

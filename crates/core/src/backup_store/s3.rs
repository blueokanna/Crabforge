use super::{Backend, Store, client, options};
use crate::aws::{Credentials, ENCODE};
use anyhow::{Context, Result, ensure};
use courierust::{courierust_body::Body, courierust_http::Request};
use percent_encoding::{percent_decode_str, utf8_percent_encode};
use sha2::{Digest, Sha256};
use std::time::SystemTime;
use url::Url;

pub(super) struct Bucket {
    pub(super) region: String,
    pub(super) root: Url,
    credentials: Credentials,
}

impl Bucket {
    pub(super) fn open(source: Url, access: &str, password: &str) -> Result<Store> {
        ensure!(
            !access.is_empty()
                && access
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"_-.".contains(&c))
                && !password.is_empty(),
            "enter an S3 access key ID and secret key"
        );
        let bucket = source.host_str().context("missing S3 bucket")?;
        ensure!(
            source.port().is_none()
                && (3..=63).contains(&bucket.len())
                && bucket.split('.').all(|part| {
                    !part.is_empty()
                        && !part.starts_with('-')
                        && !part.ends_with('-')
                        && part
                            .bytes()
                            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
                })
                && bucket.parse::<std::net::Ipv4Addr>().is_err(),
            "invalid S3 bucket name"
        );
        let mut options = options(&source)?;
        let endpoint = options
            .remove("endpoint")
            .filter(|s| !s.is_empty())
            .map(|s| Url::parse(&s))
            .transpose()
            .context("invalid S3 endpoint")?;
        let r2 = endpoint
            .as_ref()
            .and_then(Url::domain)
            .is_some_and(|d| d.ends_with(".r2.cloudflarestorage.com"));
        let region = options
            .remove("region")
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| if r2 { "auto" } else { "us-east-1" }.into());
        ensure!(
            region.len() <= 64
                && region
                    .bytes()
                    .all(|c| c.is_ascii_alphanumeric() || c == b'-'),
            "invalid S3 region"
        );
        let path_style = match options.remove("path-style").as_deref() {
            Some("yes" | "true" | "1") => true,
            Some("no" | "false" | "0") => false,
            None => bucket.contains('.') || endpoint.as_ref().is_some_and(|u| u.domain().is_none()),
            _ => anyhow::bail!("use path-style=yes or path-style=no"),
        };
        ensure!(options.is_empty(), "unsupported S3 backup option");
        let mut url = match endpoint {
            Some(url) => url,
            None => {
                let domain = if region.starts_with("cn-") {
                    "amazonaws.com.cn"
                } else {
                    "amazonaws.com"
                };
                Url::parse(&format!("https://s3.{region}.{domain}/"))?
            }
        };
        if !path_style {
            let domain = url
                .domain()
                .context("use path-style=yes for a numeric S3 endpoint")?;
            url.set_host(Some(&format!("{bucket}.{domain}")))?;
        }
        let client = client(&url, false)?;
        let mut path = String::new();
        let prefix = url
            .path()
            .trim_end_matches('/')
            .split('/')
            .skip(1)
            .chain(path_style.then_some(bucket));
        let mut root = url.clone();
        for segment in prefix.chain(source.path()[1..].split('/')) {
            let decoded = percent_decode_str(segment)
                .decode_utf8()
                .context("S3 object names must be UTF-8")?;
            ensure!(
                !decoded.contains(['/', '\\']) && !decoded.chars().any(char::is_control),
                "invalid S3 object path"
            );
            path.push('/');
            path.extend(utf8_percent_encode(&decoded, ENCODE));
        }
        url.set_path(&path);
        let key_segments = source.path()[1..].split('/').count();
        let offset = path
            .rmatch_indices('/')
            .nth(key_segments - 1)
            .context("invalid S3 object path")?
            .0;
        root.set_path(&path[..=offset]);
        let credentials = Credentials {
            access: access.into(),
            secret: password.to_owned().into(),
            token: None,
        };
        Ok(Store {
            url,
            client,
            backend: Backend::S3(Self {
                region,
                root,
                credentials,
            }),
        })
    }

    pub(super) fn sign(&self, mut request: Request<Body>, url: &Url) -> Result<Request<Body>> {
        ensure!(
            !request.body.is_stream(),
            "S3 signing requires a complete payload"
        );
        let bytes = request.body.as_bytes().unwrap_or_default();
        let headers = self.credentials.sign(
            (&self.region, "s3"),
            request.method.as_str(),
            url,
            (url.path(), url.query().unwrap_or_default()),
            &hex::encode(Sha256::digest(bytes)),
            SystemTime::now(),
        )?;
        request.headers.extend(headers.into_vec());
        Ok(request)
    }
}

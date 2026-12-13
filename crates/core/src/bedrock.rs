use crate::aws::{Credentials, ENCODE};
use anyhow::{Context, Result};
use courierust::courierust_http::HeaderMap;
use percent_encoding::utf8_percent_encode;
use sha2::{Digest, Sha256};
use std::{env, time::SystemTime};
use url::Url;

pub(crate) fn scope(url: &Url) -> Option<(&str, &'static str)> {
    let (prefix, rest) = url.host_str()?.split_once('.')?;
    let (region, domain) = rest.split_once('.')?;
    let service = match (prefix, domain) {
        ("bedrock-runtime" | "bedrock-runtime-fips", "amazonaws.com" | "amazonaws.com.cn") => {
            "bedrock"
        }
        ("bedrock-mantle", "api.aws") => "bedrock-mantle",
        _ => return None,
    };
    (url.scheme() == "https" && !region.is_empty()).then_some((region, service))
}

/// A configured API key has priority. Only AWS Bedrock hosts receive IAM signatures.
pub(crate) fn authenticate(
    request: &mut crate::exchange::Outbound,
    url: &Url,
    key_env: &str,
) -> Result<()> {
    if key_env.is_empty() && scope(url).is_some() {
        sign_request(request, url, credentials()?, SystemTime::now())?;
    }
    Ok(())
}

fn credentials() -> Result<Credentials> {
    let required = |name| {
        env::var(name)
            .ok()
            .filter(|v| !v.is_empty())
            .with_context(|| format!("Bedrock signing requires {name}"))
    };
    Ok(Credentials {
        access: required("AWS_ACCESS_KEY_ID")?,
        secret: required("AWS_SECRET_ACCESS_KEY")?.into(),
        token: env::var("AWS_SESSION_TOKEN")
            .ok()
            .filter(|v| !v.is_empty())
            .map(Into::into),
    })
}

fn sign_request(
    request: &mut crate::exchange::Outbound,
    url: &Url,
    credentials: Credentials,
    now: SystemTime,
) -> Result<()> {
    let mut digest = Sha256::new();
    for segment in &request.request.body {
        digest.update(segment);
    }
    let headers = signature(
        request.request.method.as_str(),
        url,
        &hex::encode(digest.finalize()),
        credentials,
        now,
    )?;
    request.request.headers.extend(headers.into_vec());
    Ok(())
}

pub(crate) fn catalog_headers(url: &Url) -> Result<HeaderMap> {
    signature(
        "GET",
        url,
        &hex::encode(Sha256::digest([])),
        credentials()?,
        SystemTime::now(),
    )
}

// AWS SigV4 signs the normalized, double-encoded path and sorts query pairs
// after encoding. Url already removed dot segments when it parsed the request.
fn canonical_target(url: &Url) -> (String, String) {
    let mut path = String::from("/");
    let segments = url.path().split('/').filter(|s| !s.is_empty());
    for segment in segments {
        if path.len() > 1 {
            path.push('/');
        }
        path.extend(utf8_percent_encode(segment, ENCODE));
    }
    if path.len() > 1 && url.path().ends_with('/') {
        path.push('/');
    }
    let mut pairs: Vec<_> = url
        .query_pairs()
        .map(|(k, v)| {
            (
                utf8_percent_encode(&k, ENCODE).to_string(),
                utf8_percent_encode(&v, ENCODE).to_string(),
            )
        })
        .collect();
    pairs.sort_unstable();
    let query = pairs
        .into_iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("&");
    (path, query)
}

fn signature(
    method: &str,
    url: &Url,
    payload_hash: &str,
    credentials: Credentials,
    now: SystemTime,
) -> Result<HeaderMap> {
    let scope = scope(url).context("invalid Bedrock signing host")?;
    let (path, query) = canonical_target(url);
    credentials.sign(scope, method, url, (&path, &query), payload_hash, now)
}

#[cfg(test)]
mod tests {
    use super::*;
    use bytes::Bytes;
    use std::time::{Duration, UNIX_EPOCH};

    #[test]
    fn rewritten_body_matches_botocore_reference() -> Result<()> {
        let url = "https://bedrock-runtime.eu-west-1.amazonaws.com/openai/v1/chat/completions";
        let chunks = [
            r#"{"model":"#,
            r#""openai.gpt-oss-120b-1:0""#,
            r#","stream":true}"#,
        ];
        let body = chunks.into_iter().map(Bytes::from).collect();
        let mut req = crate::exchange::Submission::post(url).segments(body)?;
        let creds = Credentials {
            access: "AKIDEXAMPLE".into(),
            secret: String::from("wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY").into(),
            token: Some(String::from("FQoGZXIvYXdzEXAMPLETOKEN").into()),
        };
        sign_request(
            &mut req,
            &Url::parse(url)?,
            creds,
            UNIX_EPOCH + Duration::from_secs(1795552519),
        )?;
        assert_eq!(
            req.request
                .headers
                .get("authorization")
                .unwrap()
                .to_str()
                .unwrap(),
            "AWS4-HMAC-SHA256 Credential=AKIDEXAMPLE/20261124/eu-west-1/bedrock/aws4_request, SignedHeaders=host;x-amz-date;x-amz-security-token, Signature=9e43ae46521e59b3521125dc5ed327d424d6cba8f6af769466dd4ff6da00e824"
        );
        assert_eq!(
            req.request
                .headers
                .get("x-amz-security-token")
                .unwrap()
                .to_str()
                .unwrap(),
            "FQoGZXIvYXdzEXAMPLETOKEN"
        );
        assert_eq!(
            req.request.body.concat(),
            br#"{"model":"openai.gpt-oss-120b-1:0","stream":true}"#
        );
        Ok(())
    }

    #[test]
    fn catalog_query_matches_aws_sdk_reference() -> Result<()> {
        let url = Url::parse(
            "https://bedrock-mantle.us-east-1.api.aws:8443/v1//models/%2F/?z=last&a=%E4%B8%AD&a=b+c&a=b%2Bc&empty",
        )?;
        let creds = Credentials {
            access: "KEY".into(),
            secret: String::from("SECRET").into(),
            token: None,
        };
        let mut request = crate::exchange::Submission::get(url.as_str()).segments(Vec::new())?;
        sign_request(
            &mut request,
            &url,
            creds,
            UNIX_EPOCH + Duration::from_secs(1795552519),
        )?;
        assert_eq!(
            request
                .request
                .headers
                .get("authorization")
                .unwrap()
                .to_str()?,
            "AWS4-HMAC-SHA256 Credential=KEY/20261124/us-east-1/bedrock-mantle/aws4_request, SignedHeaders=host;x-amz-date, Signature=e648f29c6809ee812827cdf63a22fe4fc9dacd2908562086a1e7e42abaae2603"
        );
        Ok(())
    }

    #[test]
    fn signing_scope_follows_aws_host() -> Result<()> {
        for (host, expected) in [
            (
                "bedrock-mantle.eu-west-1.api.aws",
                Some(("eu-west-1", "bedrock-mantle")),
            ),
            (
                "bedrock-runtime-fips.cn-north-1.amazonaws.com.cn",
                Some(("cn-north-1", "bedrock")),
            ),
            ("bedrock-runtime.eu-west-1.amazonaws.com.example.com", None),
        ] {
            assert_eq!(scope(&Url::parse(&format!("https://{host}/"))?), expected);
        }
        Ok(())
    }
}

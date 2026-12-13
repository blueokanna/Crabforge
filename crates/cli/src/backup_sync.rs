use anyhow::{Context, Result, ensure};
use std::io::IsTerminal;
use url::Url;
use zeroize::Zeroizing;

#[derive(clap::Args, Default)]
struct Common {
    /// WebDAV username or S3 access key ID.
    #[arg(long)]
    user: Option<String>,
    /// S3 access key ID.
    #[arg(long, conflicts_with = "user")]
    access_key_id: Option<String>,
    /// Read the storage credential from this environment variable.
    #[arg(long, group = "storage_credential")]
    password_env: Option<String>,
    /// Read the S3 secret access key from this environment variable.
    #[arg(long, group = "storage_credential")]
    secret_key_env: Option<String>,
    /// S3 signing region. Defaults to us-east-1 or auto on Cloudflare R2.
    #[arg(long)]
    region: Option<String>,
    /// Put the S3 bucket name in the path instead of the hostname.
    #[arg(long)]
    path_style: bool,
    /// Apply only if this preview revision still matches.
    #[arg(long, value_name = "REVISION")]
    apply: Option<String>,
    /// Save this reviewed destination locally. Use 0 for manual sync or 3, 15, 30 or 60 minutes.
    #[arg(long, requires = "apply", value_name = "MINUTES")]
    every: Option<u8>,
}

#[derive(clap::Args)]
pub(super) struct UsageSync {
    /// WebDAV collection URL or s3://bucket/folder.
    url: String,
    #[command(flatten)]
    common: Common,
    /// S3 service endpoint, including the scheme.
    #[arg(long)]
    endpoint: Option<String>,
}

impl UsageSync {
    pub fn execute(self, root: &std::path::Path) -> Result<()> {
        ensure!(
            matches!(
                Url::parse(self.url.trim())
                    .context("invalid usage URL")?
                    .scheme(),
                "https" | "http" | "s3"
            ),
            "usage sync requires WebDAV or S3"
        );
        Sync {
            url: self.url,
            common: self.common,
            endpoint: self.endpoint,
            ..Default::default()
        }
        .execute(root, crabforge_core::backup_sync::Section::Usage)
    }
}

#[derive(clap::Args, Default)]
pub(super) struct Sync {
    /// WebDAV URL, s3://bucket/folder, azure://account/container/folder or github://owner/repository/folder.
    url: String,
    #[command(flatten)]
    common: Common,
    /// Read the private GitHub repository token from this environment variable.
    #[arg(long, group = "storage_credential")]
    token_env: Option<String>,
    /// Read an Azure container SAS token or complete SAS URL from this variable.
    #[arg(long, group = "storage_credential")]
    sas_env: Option<String>,
    /// Read a Base64 Azure storage account key from this variable.
    #[arg(long, group = "storage_credential")]
    account_key_env: Option<String>,
    /// S3 or Azure Blob service endpoint, including the scheme.
    #[arg(long)]
    endpoint: Option<String>,
    /// Existing GitHub branch. Defaults to the repository's default branch.
    #[arg(long)]
    branch: Option<String>,
}

impl Sync {
    pub fn execute(
        &self,
        root: &std::path::Path,
        section: crabforge_core::backup_sync::Section,
    ) -> Result<()> {
        let (url, password) = self.destination()?;
        let passphrase = super::backup_passphrase()?;
        let result = section.synchronize(
            root,
            crabforge_core::backup_sync::Options {
                url: &url,
                user: self.user(),
                password: &password,
                passphrase: &passphrase,
                revision: self.common.apply.as_deref(),
            },
            self.common.every,
        )?;
        println!("{result}");
        Ok(())
    }

    pub fn user(&self) -> &str {
        self.common
            .access_key_id
            .as_deref()
            .or(self.common.user.as_deref())
            .unwrap_or_default()
    }

    pub fn destination(&self) -> Result<(String, Zeroizing<String>)> {
        let mut url = Url::parse(self.url.trim()).context("invalid backup URL")?;
        let s3 = url.scheme() == "s3";
        let github = url.scheme() == "github";
        let azure = url.scheme() == "azure";
        ensure!(
            azure || self.sas_env.is_none() && self.account_key_env.is_none(),
            "--sas-env and --account-key-env require azure://"
        );
        ensure!(
            !azure || url.query().is_none() && self.common.user.is_none(),
            "use azure://account/container without a query or username and supply credentials separately"
        );
        ensure!(
            s3 || (self.common.secret_key_env.is_none() && self.common.access_key_id.is_none()),
            "--access-key-id and --secret-key-env require s3://"
        );
        ensure!(
            github || self.token_env.is_none(),
            "--token-env requires github://"
        );
        ensure!(
            s3 || (self.common.region.is_none() && !self.common.path_style),
            "--region and --path-style require s3://"
        );
        ensure!(
            s3 || azure || self.endpoint.is_none(),
            "--endpoint requires s3:// or azure://"
        );
        ensure!(
            github || self.branch.is_none(),
            "--branch requires github://"
        );
        ensure!(
            !github || self.common.user.is_none(),
            "omit --user for GitHub sync"
        );
        ensure!(
            !s3 || !self.user().is_empty(),
            "S3 requires --access-key-id"
        );
        for (key, value) in [
            ("endpoint", self.endpoint.as_deref()),
            ("region", self.common.region.as_deref()),
            ("path-style", self.common.path_style.then_some("yes")),
            ("branch", self.branch.as_deref()),
        ] {
            if let Some(value) = value {
                url.query_pairs_mut().append_pair(key, value);
            }
        }
        let variable = self
            .common
            .password_env
            .as_ref()
            .or(self.common.secret_key_env.as_ref())
            .or(self.sas_env.as_ref())
            .or(self.account_key_env.as_ref())
            .or(self.token_env.as_ref());
        let password = if let Some(var) = variable {
            std::env::var(var)
                .context("could not read the backup credential environment variable")?
        } else if (s3 || github || azure) && std::io::stdin().is_terminal() {
            rpassword::prompt_password(if s3 {
                "S3 secret access key: "
            } else if azure {
                "Azure SAS token, container SAS URL or storage account key: "
            } else {
                "GitHub repository token: "
            })?
        } else {
            ensure!(
                !s3 && !github && !azure,
                "supply the storage credential through an environment variable for non-interactive sync"
            );
            String::new()
        };
        let password = Zeroizing::new(password);
        ensure!(
            self.sas_env.is_none() || password.contains('&'),
            "expected an Azure SAS token or SAS URL"
        );
        ensure!(
            self.account_key_env.is_none() || !password.contains('&'),
            "expected an Azure storage account key"
        );
        Ok((url.into(), password))
    }
}

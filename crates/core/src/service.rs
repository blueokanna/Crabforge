use crate::{
    catalog, config,
    gateway::{self, Attempt, Gateway, History},
    memory::{distill::schedule, tidy},
    peer::{self, PeerServer},
};
use anyhow::Result;
use std::{
    net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr},
    path::{Path, PathBuf},
    sync::Arc,
    time::Duration,
};
use tokio::{
    io::{AsyncRead, AsyncWrite},
    net::TcpListener,
    task::{JoinHandle, JoinSet},
    time::timeout,
};

mod http1;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Connection {
    Local,
    Network,
    Peer,
    Denied,
}

fn connection(ip: IpAddr, shared: bool, allowed: &[ipnet::IpNet]) -> Connection {
    let ip = ip.to_canonical();
    if ip.is_loopback() {
        Connection::Local
    } else if shared && (allowed.is_empty() || allowed.iter().any(|network| network.contains(&ip)))
    {
        Connection::Network
    } else {
        Connection::Denied
    }
}

pub(crate) async fn serve_connection(
    io: impl AsyncRead + AsyncWrite + Unpin,
    app: Arc<Gateway>,
    source: Connection,
) {
    let _ = timeout(Duration::from_secs(3600), http1::serve(io, &app, source)).await;
}

pub(crate) async fn serve_local(listener: TcpListener, app: Arc<Gateway>) -> std::io::Result<()> {
    let mut workers = JoinSet::new();
    let (shared, allowed) = app.network_policy().map_err(std::io::Error::other)?;
    loop {
        tokio::select! {
            socket=listener.accept(), if workers.len()<64=>{
                let (socket,addr)=socket?;
                workers.spawn(serve_connection(socket,app.clone(),connection(addr.ip(),shared,&allowed)));
            }
            _=workers.join_next(), if !workers.is_empty()=>(),
        }
    }
}

pub struct Service {
    pub addr: SocketAddr,
    pub peer: Option<PeerServer>,
    pub history: History,
    root: PathBuf,
    app: Arc<Gateway>,
    http: JoinHandle<std::io::Result<()>>,
    memory: JoinHandle<()>,
    catalogs: JoinHandle<()>,
}

impl Service {
    pub async fn start(dir: &Path) -> Result<Self> {
        Self::start_with_browsers(dir, Arc::default()).await
    }

    pub async fn start_with_browsers(
        dir: &Path,
        browsers: Arc<crate::webchat::Browsers>,
    ) -> Result<Self> {
        let cfg = config::load(dir)?;
        let history = History::default();
        // Keep the loopback origin in client profiles even while the same
        // port accepts requests on the system's other interfaces.
        let mut local = cfg.listen;
        let mut addr = local;
        if cfg.share_lan {
            addr.set_ip(if addr.is_ipv4() {
                Ipv4Addr::UNSPECIFIED.into()
            } else {
                Ipv6Addr::UNSPECIFIED.into()
            });
        }
        let peer_listen = cfg.peer_listen.clone();
        let allowed = cfg
            .allowed_peers
            .iter()
            .map(|s| peer::allowed_peer_id(s))
            .collect::<Result<Vec<_>, _>>()?;
        let mut app =
            gateway::router_with_key(cfg, config::gateway_key(dir)?, history.clone(), dir)?;
        Gateway::use_browsers(&mut app, browsers);
        let listener = TcpListener::bind(addr).await?;
        local.set_port(listener.local_addr()?.port());
        let peer = if peer_listen.is_empty() {
            None
        } else {
            Some(
                peer::serve(
                    peer::identity(dir)?,
                    peer::listen_address(&peer_listen)?,
                    allowed,
                    app.clone(),
                )
                .await?,
            )
        };
        let http = tokio::spawn(serve_local(listener, app.clone()));
        let root = dir.to_owned();
        let catalog_app = app.clone();
        let catalogs = tokio::spawn(async move { catalog::maintain(&root, catalog_app).await });
        let root = dir.to_owned();
        let memory = tokio::spawn(async move {
            tokio::join!(
                crate::backup_sync::maintain(&root),
                schedule::hourly(&root),
                crate::project_instructions::publication::maintain(&root),
                crate::project_instructions::sets::linked::maintain(&root),
                tidy::maintain(&root),
            );
        });
        Ok(Self {
            addr: local,
            peer,
            history,
            root: dir.to_owned(),
            app,
            http,
            memory,
            catalogs,
        })
    }

    pub fn running(&self) -> bool {
        !self.http.is_finished() && self.peer.as_ref().is_none_or(|p| !p.task.is_finished())
    }

    pub fn attempts(&self) -> (Vec<Attempt>, Vec<Attempt>) {
        self.app.attempts()
    }

    pub fn usage_failures(&self) -> u64 {
        self.app
            .journal
            .as_ref()
            .map_or(0, |writer| writer.failures())
    }

    pub fn otel_failures(&self) -> u64 {
        self.app
            .exporter
            .as_ref()
            .map_or(0, |exporter| exporter.failures())
    }

    pub async fn flush_usage(&self) {
        if let Some(writer) = &self.app.journal {
            writer.flush().await;
        }
    }

    pub fn reload_model_catalog(&self) -> Result<()> {
        catalog::publish_catalog(&self.root, &self.app)
    }

    pub fn browsers(&self) -> Arc<crate::webchat::Browsers> {
        self.app.browsers().clone()
    }

    pub async fn sign_out_subscription(&self, account: config::AccountSubscription) -> Result<()> {
        self.app.sign_out_subscription(account).await
    }

    pub async fn refresh_provider(
        dir: &Path,
        id: &str,
        browsers: &crate::webchat::Browsers,
    ) -> Result<()> {
        catalog::refresh_provider_using(dir, id, browsers).await?;
        Ok(())
    }

    pub async fn wait(&mut self) -> Result<()> {
        if let Some(p) = &mut self.peer {
            tokio::select! {r=&mut p.task=>r??,r=&mut self.http=>r??}
        } else {
            (&mut self.http).await??;
        }
        Ok(())
    }

    pub async fn stop(mut self) {
        self.app.stop_streams();
        self.http.abort();
        self.memory.abort();
        self.catalogs.abort();
        if let Some(p) = self.peer.take() {
            p.task.abort();
            let _ = p.task.await;
        }
        let _ = (&mut self.http).await;
        let _ = (&mut self.memory).await;
        let _ = (&mut self.catalogs).await;
        self.app.key_queue.flush().await;
        self.flush_usage().await;
        if let Some(exporter) = &self.app.exporter {
            exporter.stop().await;
        }
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        self.app.stop_streams();
        self.http.abort();
        self.memory.abort();
        self.catalogs.abort();
        if let Some(p) = &self.peer {
            p.task.abort();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restrict_network_clients_by_connection_address() -> Result<()> {
        let cfg = config::Config::parse(
            r#"{"share_lan":true,"allowed_ips":["192.0.2.0/24","2001:db8::1"]}"#,
        )?;
        let allowed = cfg.networks()?;
        for (ip, expected) in [
            ("127.0.0.1", Connection::Local),
            ("::1", Connection::Local),
            ("::ffff:192.0.2.5", Connection::Network),
            ("192.0.2.100", Connection::Network),
            ("192.0.3.1", Connection::Denied),
            ("2001:db8::1", Connection::Network),
            ("2001:db8::2", Connection::Denied),
        ] {
            assert_eq!(connection(ip.parse()?, true, &allowed), expected);
        }
        assert_eq!(
            connection("192.0.2.5".parse()?, false, &allowed),
            Connection::Denied
        );
        for bad in ["example.com", "0.0.0.0/33", "127.0.0.1/8", "::/129"] {
            assert!(config::Config::parse(&format!(r#"{{"allowed_ips":["{bad}"]}}"#)).is_err());
        }
        Ok(())
    }
}

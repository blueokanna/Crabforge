use std::{io, net::SocketAddr, sync::Arc};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    runtime::Handle,
};
use tokio_util::sync::CancellationToken;
use ureq::{
    Agent, Error,
    config::Config,
    unversioned::{
        resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver},
        transport::{
            Buffers, ConnectProxyConnector, ConnectionDetails, Connector, Either, LazyBuffers,
            NextTimeout, RustlsConnector, ShutdownHandle, Transport, time::Duration,
        },
    },
};

pub(super) fn agent(config: Config, resolver: impl Resolver) -> Agent {
    let chain = ConnectProxyConnector::default()
        .chain(SocketConnector)
        .chain(RustlsConnector::default());
    Agent::with_parts(config, chain, resolver)
}

#[derive(Debug, Default)]
pub(super) struct UpstreamResolver(DefaultResolver);

impl Resolver for UpstreamResolver {
    fn resolve(
        &self,
        uri: &http::Uri,
        config: &Config,
        mut timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, Error> {
        if let (Some(scheme), Some(authority)) = (uri.scheme(), uri.authority())
            && DefaultResolver::host_and_port(scheme, authority)
                .is_some_and(|address| address.parse::<SocketAddr>().is_ok())
        {
            // A numeric address needs no DNS lookup or timeout thread.
            timeout.after = Duration::NotHappening;
        }
        self.0.resolve(uri, config, timeout)
    }
}

#[derive(Debug, Default)]
struct Cancel(CancellationToken);

/// Filter the exact address list passed to TcpStream::connect. Never perform
/// a second lookup and never fall back to a private member of a mixed answer.
#[derive(Debug, Default)]
pub(super) struct PublicResolver(UpstreamResolver);

impl Resolver for PublicResolver {
    fn resolve(
        &self,
        uri: &http::Uri,
        config: &Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, Error> {
        let addrs = self.0.resolve(uri, config, timeout)?;
        if !all_public(&addrs) {
            return Err(Error::HostNotFound);
        }
        Ok(addrs)
    }
}

fn all_public(addrs: &[SocketAddr]) -> bool {
    !addrs.is_empty() && addrs.iter().all(|a| public_ip(a.ip()))
}

pub(super) fn public_ip(ip: std::net::IpAddr) -> bool {
    use std::net::IpAddr;
    match ip {
        IpAddr::V4(v4) => !matches!(
            v4.octets(),
            [0 | 10 | 127 | 224..=255, ..]
                | [100, 64..=127, ..]
                | [169, 254, ..]
                | [172, 16..=31, ..]
                | [192, 0, 0 | 2, _]
                | [192, 88, 99, _]
                | [192, 168, ..]
                | [198, 18 | 19, ..]
                | [198, 51, 100, _]
                | [203, 0, 113, _]
                | [168, 63, 129, 16]
        ),
        // Global unicast only. Exclude transition ranges, special-purpose
        // assignments and documentation networks, including 3fff::/20.
        IpAddr::V6(v6) => {
            matches!(v6.segments()[0], 0x2000..=0x3fff)
                && !matches!(
                    v6.segments(),
                    [0x2001, 0..=0x1ff | 0xdb8, ..] | [0x2002, ..] | [0x3fff, 0..=0xfff, ..]
                )
        }
    }
}

impl ShutdownHandle for Cancel {
    fn shutdown(&self) {
        self.0.cancel();
    }
}

impl Cancel {
    // ureq drives the codec on a blocking worker. A cancelled Tokio socket operation
    // wakes that worker even if the remote server never writes again or observes EOF.
    fn wait<T>(
        &self,
        timeout: NextTimeout,
        operation: impl Future<Output = io::Result<T>>,
    ) -> Result<T, Error> {
        Handle::current().block_on(async {
            tokio::select! {
                biased;
                _ = self.0.cancelled() => Err(io::Error::new(io::ErrorKind::ConnectionAborted, "request cancelled").into()),
                result = async {
                    match timeout.after {
                        Duration::Exact(left) => tokio::time::timeout(left, operation).await.map_err(|_| Error::Timeout(timeout.reason))?,
                        Duration::NotHappening => operation.await,
                    }.map_err(Error::from)
                } => result,
            }
        })
    }
}

#[derive(Debug)]
struct SocketConnector;

impl<In: Transport> Connector<In> for SocketConnector {
    type Out = Either<In, Socket>;

    fn connect(
        &self,
        details: &ConnectionDetails,
        chained: Option<In>,
    ) -> Result<Option<Self::Out>, Error> {
        if let Some(tunnel) = chained {
            return Ok(Some(Either::A(tunnel)));
        }
        if details.config.proxy().is_some() {
            return Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "expected an HTTP or HTTPS CONNECT proxy",
            )
            .into());
        }
        let cancel = Arc::new(Cancel::default());
        (details.register_shutdown)(Arc::downgrade(&cancel) as _)?;
        let tcp = cancel.wait(details.timeout, TcpStream::connect(&details.addrs[..]))?;
        tcp.set_nodelay(details.config.no_delay())?;
        let buffers = LazyBuffers::new(
            details.config.input_buffer_size(),
            details.config.output_buffer_size(),
        );
        Ok(Some(Either::B(Socket {
            tcp,
            cancel,
            buffers,
        })))
    }
}

#[derive(Debug)]
struct Socket {
    tcp: TcpStream,
    cancel: Arc<Cancel>,
    buffers: LazyBuffers,
}

impl Transport for Socket {
    fn buffers(&mut self) -> &mut dyn Buffers {
        &mut self.buffers
    }

    fn transmit_output(&mut self, amount: usize, timeout: NextTimeout) -> Result<(), Error> {
        self.cancel.wait(
            timeout.for_write(),
            self.tcp.write_all(&self.buffers.output()[..amount]),
        )
    }

    fn await_input(&mut self, timeout: NextTimeout) -> Result<bool, Error> {
        let size = self.cancel.wait(
            timeout.for_read(),
            self.tcp.read(self.buffers.input_append_buf()),
        )?;
        self.buffers.input_appended(size);
        Ok(size > 0)
    }

    fn is_open(&mut self) -> bool {
        matches!(self.tcp.try_read(&mut [0]), Err(e) if e.kind() == io::ErrorKind::WouldBlock)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ureq::config::IpFamily;

    #[test]
    fn public_resolver_only_connects_to_public_unicast() -> anyhow::Result<()> {
        let public = "1.1.1.1:443".parse()?;
        let local = "[::1]:443".parse()?;
        assert!(!all_public(&[]));
        assert!(!all_public(&[public, local]));
        assert!(!all_public(&[local, public]));
        assert!(all_public(&[public, "[2606:4700:4700::1111]:443".parse()?]));
        for address in [
            "0.0.0.0",
            "10.0.0.1",
            "100.100.100.200",
            "169.254.169.254",
            "172.31.255.255",
            "192.168.2.3",
            "198.18.0.1",
            "224.0.0.1",
            "::1",
            "::ffff:127.0.0.1",
            "64:ff9b::a00:1",
            "2002:7f00:1::1",
            "fd00::1",
            "fe80::1",
            "2001:db8::1",
        ] {
            assert!(!public_ip(address.parse()?), "{address}");
        }
        let resolver = PublicResolver::default();
        let config = Agent::config_builder().build();
        for host in ["127.0.0.1", "[::1]", "[::ffff:10.1.2.3]"] {
            assert!(
                resolver
                    .resolve(
                        &format!("http://{host}/").parse()?,
                        &config,
                        NextTimeout::default()
                    )
                    .is_err()
            );
        }
        for host in ["1.1.1.1", "[2606:4700:4700::1111]"] {
            let addresses = resolver.resolve(
                &format!("https://{host}/").parse()?,
                &config,
                NextTimeout::default(),
            )?;
            assert_eq!(
                &addresses[..],
                &[format!("{host}:443").parse::<SocketAddr>()?]
            );
        }
        Ok(())
    }

    #[test]
    fn resolver_keeps_default_ports_and_address_family() -> anyhow::Result<()> {
        let resolver = UpstreamResolver::default();
        let config = Agent::config_builder().build();
        for (uri, address) in [
            ("http://127.0.0.1/", "127.0.0.1:80"),
            ("https://[::1]/", "[::1]:443"),
            ("http://[::1]:8080/", "[::1]:8080"),
        ] {
            let resolved = resolver.resolve(&uri.parse()?, &config, NextTimeout::default())?;
            assert_eq!(&resolved[..], &[address.parse::<SocketAddr>()?]);
        }
        let ipv4 = Agent::config_builder()
            .ip_family(IpFamily::Ipv4Only)
            .build();
        let result = resolver.resolve(&"http://[::1]/".parse()?, &ipv4, NextTimeout::default());
        assert!(matches!(result, Err(Error::HostNotFound)));
        Ok(())
    }
}

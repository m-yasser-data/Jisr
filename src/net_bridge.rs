//! Pure-Rust Zero-Trust Net-Bridge Proxy (`src/net_bridge.rs`):
//! - HTTP CONNECT + HTTP forward proxy + SOCKS5 (RFC 1928 / RFC 1929)
//! - Defaults to `127.0.0.1:8766` (USB `adb reverse` safe mode) and disabled on startup
//! - Ephemeral RAM-only `(proxy_user, proxy_pass)` rotated on enable, cleared on disable / Panic Lock
//! - Mandatory HTTP 407 / SOCKS5 0x02 auth in LAN mode (`subtle::ConstantTimeEq` + `authenticate_bearer_token`)
//! - HTTP forward proxy header & URI sanitization (`Proxy-Authorization`/`Proxy-Connection` stripped, absolute->origin)
//! - Strict anti-SSRF destination validation on ALL DNS-resolved IPs (unwrapping IPv4-mapped/compatible IPv6)
//! - 64 concurrent tunnel cap (`Semaphore`), 60s idle timeout, instant Panic Lock disconnect (`watch` generation)

use crate::api::TrayRuntimeFlags;
use crate::security::{ct_eq_str, random_hex_128, validate_rfc1918_ipv4, AuthError, SecurityManager};
use serde::Serialize;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{lookup_host, TcpListener, TcpStream};
use tokio::sync::{watch, OwnedSemaphorePermit, Semaphore};

const MAX_HTTP_HEADER_BYTES: usize = 16 * 1024;
const RELAY_BUF_SIZE: usize = 16 * 1024;

#[derive(Clone)]
struct ProxyCredentials {
    user: String,
    pass: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct NetBridgeStatus {
    pub enabled: bool,
    pub bind_mode: String,
    pub listen_addr: Option<String>,
    pub proxy_port: u16,
    pub auth_required: bool,
    pub proxy_user: Option<String>,
    pub proxy_pass: Option<String>,
    pub active_tunnels: usize,
    pub max_concurrent_tunnels: usize,
    pub total_rx_bytes: u64,
    pub total_tx_bytes: u64,
    pub rx_kbps: f64,
    pub tx_kbps: f64,
}

#[derive(Clone)]
struct ListenerConfig {
    enabled: bool,
    bind_mode: String,
    generation: u64,
}

struct MeterSample {
    at: Instant,
    rx_bytes: u64,
    tx_bytes: u64,
    rx_kbps: f64,
    tx_kbps: f64,
}

struct ActiveTunnelGuard {
    counter: Arc<AtomicUsize>,
    _permit: OwnedSemaphorePermit,
}

impl ActiveTunnelGuard {
    fn new(counter: Arc<AtomicUsize>, permit: OwnedSemaphorePermit) -> Self {
        counter.fetch_add(1, Ordering::SeqCst);
        Self {
            counter,
            _permit: permit,
        }
    }
}

impl Drop for ActiveTunnelGuard {
    fn drop(&mut self) {
        self.counter.fetch_sub(1, Ordering::SeqCst);
    }
}

pub struct NetBridgeManager {
    security: Arc<SecurityManager>,
    tray_flags: Arc<TrayRuntimeFlags>,
    enabled: AtomicBool,
    bind_mode: Mutex<String>,
    credentials: Mutex<Option<ProxyCredentials>>,
    config_tx: watch::Sender<ListenerConfig>,
    tunnel_cancel_tx: watch::Sender<u64>,
    tunnel_semaphore: Arc<Semaphore>,
    active_tunnels: Arc<AtomicUsize>,
    total_rx_bytes: Arc<AtomicU64>,
    total_tx_bytes: Arc<AtomicU64>,
    meter: Mutex<MeterSample>,
}

impl NetBridgeManager {
    pub fn new(security: Arc<SecurityManager>, tray_flags: Arc<TrayRuntimeFlags>) -> Arc<Self> {
        let policy = security.policy();
        let initial_enabled = policy.net_bridge.enabled_on_startup;
        let initial_bind_mode = if policy.net_bridge.bind_mode.eq_ignore_ascii_case("lan") {
            "lan".to_string()
        } else {
            "loopback".to_string()
        };
        let initial_creds = if initial_enabled {
            Some(ProxyCredentials {
                user: "jisr".to_string(),
                pass: random_hex_128()[..16].to_string(),
            })
        } else {
            None
        };

        tray_flags
            .net_bridge_enabled
            .store(initial_enabled, Ordering::SeqCst);
        tray_flags
            .lan_port
            .store(policy.net_bridge.proxy_port, Ordering::SeqCst);

        let (config_tx, _) = watch::channel(ListenerConfig {
            enabled: initial_enabled,
            bind_mode: initial_bind_mode.clone(),
            generation: 0,
        });
        let (tunnel_cancel_tx, _) = watch::channel(0u64);

        let max_tunnels = policy.net_bridge.max_concurrent_tunnels.max(1);
        Arc::new(Self {
            security,
            tray_flags,
            enabled: AtomicBool::new(initial_enabled),
            bind_mode: Mutex::new(initial_bind_mode),
            credentials: Mutex::new(initial_creds),
            config_tx,
            tunnel_cancel_tx,
            tunnel_semaphore: Arc::new(Semaphore::new(max_tunnels)),
            active_tunnels: Arc::new(AtomicUsize::new(0)),
            total_rx_bytes: Arc::new(AtomicU64::new(0)),
            total_tx_bytes: Arc::new(AtomicU64::new(0)),
            meter: Mutex::new(MeterSample {
                at: Instant::now(),
                rx_bytes: 0,
                tx_bytes: 0,
                rx_kbps: 0.0,
                tx_kbps: 0.0,
            }),
        })
    }

    pub fn is_enabled(&self) -> bool {
        self.enabled.load(Ordering::SeqCst)
    }

    pub fn current_bind_mode(&self) -> String {
        self.bind_mode
            .lock()
            .map(|g| g.clone())
            .unwrap_or_else(|_| "loopback".to_string())
    }

    pub fn set_enabled(&self, enabled: bool, actor: &str) -> Result<NetBridgeStatus, String> {
        let mode = self.current_bind_mode();
        self.configure(Some(enabled), Some(&mode), actor)
    }

    pub fn configure(
        &self,
        enabled_opt: Option<bool>,
        bind_mode_opt: Option<&str>,
        actor: &str,
    ) -> Result<NetBridgeStatus, String> {
        let target_enabled = enabled_opt.unwrap_or_else(|| self.is_enabled());
        if target_enabled && self.security.is_panic_locked() {
            return Err("لا يمكن تشغيل جسر الشبكة أثناء تفعيل القفل الطارئ.".to_string());
        }

        let target_mode = match bind_mode_opt {
            Some(m) => {
                let low = m.trim().to_ascii_lowercase();
                if low != "loopback" && low != "lan" {
                    return Err("وضع الربط يجب أن يكون loopback أو lan.".to_string());
                }
                low
            }
            None => self.current_bind_mode(),
        };

        if target_enabled && target_mode == "lan" && self.security.active_lan_ip().is_none() {
            self.security.select_lan_ipv4().map_err(|e| {
                format!("تعذر تفعيل جسر الشبكة على LAN بسبب سياسة الشبكة المحلية: {e}")
            })?;
        }

        let was_enabled = self.enabled.load(Ordering::SeqCst);
        let prev_mode = self.current_bind_mode();

        if target_enabled {
            if !was_enabled || self.credentials.lock().map(|g| g.is_none()).unwrap_or(true) {
                let creds = ProxyCredentials {
                    user: "jisr".to_string(),
                    pass: random_hex_128()[..16].to_string(),
                };
                if let Ok(mut guard) = self.credentials.lock() {
                    *guard = Some(creds);
                }
            }
        } else {
            if let Ok(mut guard) = self.credentials.lock() {
                *guard = None;
            }
            self.bump_tunnel_cancel();
        }

        if was_enabled && target_enabled && prev_mode != target_mode {
            self.bump_tunnel_cancel();
        }

        if let Ok(mut guard) = self.bind_mode.lock() {
            *guard = target_mode.clone();
        }
        self.enabled.store(target_enabled, Ordering::SeqCst);
        self.tray_flags
            .net_bridge_enabled
            .store(target_enabled, Ordering::SeqCst);

        let gen = self.config_tx.borrow().generation.wrapping_add(1);
        let _ = self.config_tx.send(ListenerConfig {
            enabled: target_enabled,
            bind_mode: target_mode.clone(),
            generation: gen,
        });

        self.security.audit(
            "NET_BRIDGE_UPDATED",
            None,
            None,
            &format!("actor={actor} enabled={target_enabled} bind_mode={target_mode}"),
        );

        Ok(self.status())
    }

    pub fn handle_panic_lock(&self) {
        self.enabled.store(false, Ordering::SeqCst);
        self.tray_flags
            .net_bridge_enabled
            .store(false, Ordering::SeqCst);
        if let Ok(mut guard) = self.credentials.lock() {
            *guard = None;
        }
        self.bump_tunnel_cancel();
        let gen = self.config_tx.borrow().generation.wrapping_add(1);
        let mode = self.current_bind_mode();
        let _ = self.config_tx.send(ListenerConfig {
            enabled: false,
            bind_mode: mode,
            generation: gen,
        });
    }

    fn bump_tunnel_cancel(&self) {
        let next = self.tunnel_cancel_tx.borrow().wrapping_add(1);
        let _ = self.tunnel_cancel_tx.send(next);
    }

    fn resolve_bind_ip(&self, mode: &str) -> Result<IpAddr, String> {
        if mode == "lan" {
            if let Some(ip) = self.security.active_lan_ip() {
                return Ok(ip);
            }
            let ip = self.security.select_lan_ipv4()?;
            Ok(IpAddr::V4(ip))
        } else {
            Ok(IpAddr::V4(Ipv4Addr::LOCALHOST))
        }
    }

    pub fn status(&self) -> NetBridgeStatus {
        let enabled = self.is_enabled();
        let bind_mode = self.current_bind_mode();
        let proxy_port = self.security.policy().net_bridge.proxy_port;

        let listen_addr = if enabled {
            self.resolve_bind_ip(&bind_mode)
                .ok()
                .map(|ip| format!("{ip}:{proxy_port}"))
        } else {
            None
        };

        let (proxy_user, proxy_pass) = if enabled {
            self.credentials
                .lock()
                .ok()
                .and_then(|g| g.clone())
                .map(|c| (Some(c.user), Some(c.pass)))
                .unwrap_or((None, None))
        } else {
            (None, None)
        };

        let total_rx = self.total_rx_bytes.load(Ordering::Relaxed);
        let total_tx = self.total_tx_bytes.load(Ordering::Relaxed);
        let (rx_kbps, tx_kbps) = self.sample_kbps(total_rx, total_tx);

        NetBridgeStatus {
            enabled,
            bind_mode: bind_mode.clone(),
            listen_addr,
            proxy_port,
            auth_required: bind_mode == "lan",
            proxy_user,
            proxy_pass,
            active_tunnels: self.active_tunnels.load(Ordering::Relaxed),
            max_concurrent_tunnels: self.security.policy().net_bridge.max_concurrent_tunnels,
            total_rx_bytes: total_rx,
            total_tx_bytes: total_tx,
            rx_kbps,
            tx_kbps,
        }
    }

    fn sample_kbps(&self, total_rx: u64, total_tx: u64) -> (f64, f64) {
        let Ok(mut m) = self.meter.lock() else {
            return (0.0, 0.0);
        };
        let now = Instant::now();
        let elapsed = now.saturating_duration_since(m.at).as_secs_f64();
        if elapsed >= 0.5 {
            let drx = total_rx.saturating_sub(m.rx_bytes) as f64;
            let dtx = total_tx.saturating_sub(m.tx_bytes) as f64;
            m.rx_kbps = ((drx / 1024.0 / elapsed) * 10.0).round() / 10.0;
            m.tx_kbps = ((dtx / 1024.0 / elapsed) * 10.0).round() / 10.0;
            m.at = now;
            m.rx_bytes = total_rx;
            m.tx_bytes = total_tx;
        }
        (m.rx_kbps, m.tx_kbps)
    }

    fn verify_proxy_credentials(&self, peer_ip: IpAddr, user: &str, pass: &str) -> Result<(), AuthError> {
        if let Err(retry_after_secs) = self.security.check_rate_limit(peer_ip) {
            return Err(AuthError::RateLimited { retry_after_secs });
        }

        let creds_match = self
            .credentials
            .lock()
            .ok()
            .and_then(|g| g.clone())
            .map(|c| ct_eq_str(user, &c.user) && ct_eq_str(pass, &c.pass))
            .unwrap_or(false);

        if creds_match {
            return Ok(());
        }

        if !pass.trim().is_empty() {
            return self
                .security
                .authenticate_bearer_token(peer_ip, pass)
                .map(|_| ());
        }

        if let Some(retry_after_secs) = self.security.record_auth_failure(peer_ip, "net_bridge_proxy") {
            return Err(AuthError::RateLimited { retry_after_secs });
        }
        Err(AuthError::Unauthorized)
    }

    /// Background listener manager spawned in `main.rs`.
    pub async fn run_listener_manager(
        self: Arc<Self>,
        mut shutdown_rx: watch::Receiver<bool>,
    ) {
        let mut config_rx = self.config_tx.subscribe();
        let mut panic_rx = self.security.subscribe_panic();
        let mut active_stop_tx: Option<watch::Sender<bool>> = None;
        let mut active_task: Option<tokio::task::JoinHandle<()>> = None;
        let mut active_gen: Option<u64> = None;

        loop {
            let cfg = config_rx.borrow().clone();
            let want_run = cfg.enabled && !*shutdown_rx.borrow() && !self.security.is_panic_locked();

            if (!want_run || active_gen != Some(cfg.generation)) && active_task.is_some() {
                if let Some(tx) = active_stop_tx.take() {
                    let _ = tx.send(true);
                }
                if let Some(t) = active_task.take() {
                    let _ = t.await;
                }
                active_gen = None;
            }

            if want_run && active_task.is_none() {
                let port = self.security.policy().net_bridge.proxy_port;
                match self.resolve_bind_ip(&cfg.bind_mode) {
                    Ok(ip) => {
                        let addr = SocketAddr::new(ip, port);
                        match TcpListener::bind(addr).await {
                            Ok(listener) => {
                                let (stop_tx, stop_rx) = watch::channel(false);
                                let mgr = Arc::clone(&self);
                                let task = tokio::spawn(mgr.accept_loop(listener, stop_rx));
                                active_stop_tx = Some(stop_tx);
                                active_task = Some(task);
                                active_gen = Some(cfg.generation);
                            }
                            Err(e) => {
                                self.security.audit(
                                    "NET_BRIDGE_BIND_FAILED",
                                    None,
                                    None,
                                    &format!("addr={addr} err={e}"),
                                );
                                self.enabled.store(false, Ordering::SeqCst);
                                self.tray_flags
                                    .net_bridge_enabled
                                    .store(false, Ordering::SeqCst);
                                if let Ok(mut g) = self.credentials.lock() {
                                    *g = None;
                                }
                            }
                        }
                    }
                    Err(e) => {
                        self.security
                            .audit("NET_BRIDGE_BIND_BLOCKED", None, None, &e);
                        self.enabled.store(false, Ordering::SeqCst);
                        self.tray_flags
                            .net_bridge_enabled
                            .store(false, Ordering::SeqCst);
                    }
                }
            }

            if *shutdown_rx.borrow() {
                break;
            }

            tokio::select! {
                res = config_rx.changed() => {
                    if res.is_err() {
                        break;
                    }
                }
                _ = panic_rx.recv() => {
                    self.handle_panic_lock();
                }
                res = shutdown_rx.changed() => {
                    if res.is_err() || *shutdown_rx.borrow() {
                        break;
                    }
                }
            }
        }

        if let Some(tx) = active_stop_tx.take() {
            let _ = tx.send(true);
        }
        if let Some(t) = active_task.take() {
            let _ = t.await;
        }
        self.bump_tunnel_cancel();
    }

    async fn accept_loop(self: Arc<Self>, listener: TcpListener, mut stop_rx: watch::Receiver<bool>) {
        loop {
            tokio::select! {
                _ = stop_rx.changed() => {
                    if *stop_rx.borrow() {
                        break;
                    }
                }
                accept_res = listener.accept() => {
                    let Ok((stream, peer_addr)) = accept_res else {
                        break;
                    };
                    let peer_ip = peer_addr.ip();

                    if self.security.is_panic_locked() || !self.is_enabled() {
                        drop(stream);
                        continue;
                    }

                    if !peer_ip.is_loopback() && self.security.policy().network.enforce_rfc1918_only {
                        let ok_rfc = match peer_ip {
                            IpAddr::V4(v4) => validate_rfc1918_ipv4(v4),
                            IpAddr::V6(_) => false,
                        };
                        if !ok_rfc {
                            self.security.audit(
                                "NET_BRIDGE_PEER_REJECTED",
                                Some(peer_ip),
                                None,
                                "Non-RFC1918 peer rejected",
                            );
                            drop(stream);
                            continue;
                        }
                    }

                    if self.security.check_rate_limit(peer_ip).is_err() {
                        drop(stream);
                        continue;
                    }

                    let Ok(permit) = self.tunnel_semaphore.clone().try_acquire_owned() else {
                        self.security.audit(
                            "NET_BRIDGE_TUNNEL_CAP",
                            Some(peer_ip),
                            None,
                            "64 concurrent tunnel cap reached",
                        );
                        drop(stream);
                        continue;
                    };

                    let mgr = Arc::clone(&self);
                    tokio::spawn(async move {
                        let _guard = ActiveTunnelGuard::new(Arc::clone(&mgr.active_tunnels), permit);
                        let _ = mgr.handle_client_connection(stream, peer_ip).await;
                    });
                }
            }
        }
    }

    pub async fn handle_client_connection(
        self: Arc<Self>,
        client: TcpStream,
        peer_ip: IpAddr,
    ) -> Result<(), String> {
        let _ = client.set_nodelay(true);
        let require_auth = self.current_bind_mode() == "lan" || !peer_ip.is_loopback();
        let mut cancel_rx = self.tunnel_cancel_tx.subscribe();
        let start_gen = *cancel_rx.borrow();
        if self.security.is_panic_locked() || !self.is_enabled() {
            return Ok(());
        }

        let mut peek_buf = [0u8; 1];
        let n = tokio::select! {
            _ = wait_cancelled(&mut cancel_rx, start_gen, &self.security) => {
                return Err("Tunnel cancelled before handshake".to_string());
            }
            res = tokio::time::timeout(Duration::from_secs(10), client.peek(&mut peek_buf)) => {
                res.map_err(|_| "Client handshake timeout".to_string())?
                    .map_err(|e| format!("Client peek failed: {e}"))?
            }
        };
        if n == 0 {
            return Ok(());
        }

        if peek_buf[0] == 0x05 {
            self.handle_socks5(client, peer_ip, require_auth, cancel_rx, start_gen)
                .await
        } else {
            self.handle_http_proxy(client, peer_ip, require_auth, cancel_rx, start_gen)
                .await
        }
    }

    // -------------------------------------------------------------------------
    // SOCKS5 (RFC 1928 + RFC 1929 Username/Password Auth)
    // -------------------------------------------------------------------------

    async fn handle_socks5(
        self: Arc<Self>,
        client: TcpStream,
        peer_ip: IpAddr,
        require_auth: bool,
        mut cancel_rx: watch::Receiver<u64>,
        start_gen: u64,
    ) -> Result<(), String> {
        let (client, upstream) = tokio::select! {
            _ = wait_cancelled(&mut cancel_rx, start_gen, &self.security) => {
                return Err("SOCKS5 tunnel cancelled".to_string());
            }
            res = self.socks5_handshake_and_connect(client, peer_ip, require_auth) => res?
        };

        self.relay_bidirectional(client, upstream, cancel_rx, start_gen)
            .await;
        Ok(())
    }

    async fn socks5_handshake_and_connect(
        &self,
        mut client: TcpStream,
        peer_ip: IpAddr,
        require_auth: bool,
    ) -> Result<(TcpStream, TcpStream), String> {
        let (target_host, target_port) = tokio::time::timeout(Duration::from_secs(15), async {
            let mut head = [0u8; 2];
            client
                .read_exact(&mut head)
                .await
                .map_err(|e| format!("SOCKS5 greeting read failed: {e}"))?;
            if head[0] != 0x05 || head[1] == 0 {
                return Err("Invalid SOCKS5 greeting".to_string());
            }

            let mut methods = vec![0u8; head[1] as usize];
            client
                .read_exact(&mut methods)
                .await
                .map_err(|e| format!("SOCKS5 methods read failed: {e}"))?;

            let selected_method = if require_auth {
                if methods.contains(&0x02) {
                    0x02u8
                } else {
                    let _ = client.write_all(&[0x05, 0xFF]).await;
                    return Err("SOCKS5 auth required in LAN mode".to_string());
                }
            } else if methods.contains(&0x00) {
                0x00u8
            } else if methods.contains(&0x02) {
                0x02u8
            } else {
                let _ = client.write_all(&[0x05, 0xFF]).await;
                return Err("No acceptable SOCKS5 auth method".to_string());
            };

            client
                .write_all(&[0x05, selected_method])
                .await
                .map_err(|e| format!("SOCKS5 method reply failed: {e}"))?;

            if selected_method == 0x02 {
                let mut auth_head = [0u8; 2];
                client
                    .read_exact(&mut auth_head)
                    .await
                    .map_err(|e| format!("SOCKS5 auth header failed: {e}"))?;
                if auth_head[0] != 0x01 {
                    let _ = client.write_all(&[0x01, 0x01]).await;
                    return Err("Unsupported SOCKS5 auth version".to_string());
                }
                let ulen = auth_head[1] as usize;
                let mut uname_bytes = vec![0u8; ulen];
                if ulen > 0 {
                    client
                        .read_exact(&mut uname_bytes)
                        .await
                        .map_err(|e| format!("SOCKS5 username read failed: {e}"))?;
                }
                let mut plen_buf = [0u8; 1];
                client
                    .read_exact(&mut plen_buf)
                    .await
                    .map_err(|e| format!("SOCKS5 passlen read failed: {e}"))?;
                let plen = plen_buf[0] as usize;
                let mut pass_bytes = vec![0u8; plen];
                if plen > 0 {
                    client
                        .read_exact(&mut pass_bytes)
                        .await
                        .map_err(|e| format!("SOCKS5 pass read failed: {e}"))?;
                }

                let uname = String::from_utf8(uname_bytes).unwrap_or_default();
                let pass = String::from_utf8(pass_bytes).unwrap_or_default();
                if self.verify_proxy_credentials(peer_ip, &uname, &pass).is_err() {
                    let _ = client.write_all(&[0x01, 0x01]).await;
                    return Err("SOCKS5 authentication failed".to_string());
                }
                client
                    .write_all(&[0x01, 0x00])
                    .await
                    .map_err(|e| format!("SOCKS5 auth ack failed: {e}"))?;
            }

            let mut req_head = [0u8; 4];
            client
                .read_exact(&mut req_head)
                .await
                .map_err(|e| format!("SOCKS5 request read failed: {e}"))?;
            if req_head[0] != 0x05 || req_head[1] != 0x01 {
                let _ = client
                    .write_all(&[0x05, 0x07, 0x00, 0x01, 0, 0, 0, 0, 0, 0])
                    .await;
                return Err("Unsupported SOCKS5 command".to_string());
            }

            let target_host = match req_head[3] {
                0x01 => {
                    let mut ip4 = [0u8; 4];
                    client
                        .read_exact(&mut ip4)
                        .await
                        .map_err(|e| format!("SOCKS5 IPv4 read failed: {e}"))?;
                    Ipv4Addr::from(ip4).to_string()
                }
                0x03 => {
                    let mut dlen = [0u8; 1];
                    client
                        .read_exact(&mut dlen)
                        .await
                        .map_err(|e| format!("SOCKS5 domain len failed: {e}"))?;
                    let mut domain = vec![0u8; dlen[0] as usize];
                    client
                        .read_exact(&mut domain)
                        .await
                        .map_err(|e| format!("SOCKS5 domain read failed: {e}"))?;
                    String::from_utf8(domain)
                        .map_err(|_| "Invalid UTF-8 SOCKS5 domain".to_string())?
                }
                0x04 => {
                    let mut ip6 = [0u8; 16];
                    client
                        .read_exact(&mut ip6)
                        .await
                        .map_err(|e| format!("SOCKS5 IPv6 read failed: {e}"))?;
                    Ipv6Addr::from(ip6).to_string()
                }
                _ => {
                    let _ = client
                        .write_all(&[0x05, 0x08, 0x00, 0x01, 0, 0, 0, 0, 0, 0])
                        .await;
                    return Err("Unsupported SOCKS5 address type".to_string());
                }
            };

            let mut port_buf = [0u8; 2];
            client
                .read_exact(&mut port_buf)
                .await
                .map_err(|e| format!("SOCKS5 port read failed: {e}"))?;
            let target_port = u16::from_be_bytes(port_buf);
            Ok((target_host, target_port))
        })
        .await
        .map_err(|_| "SOCKS5 handshake timeout".to_string())??;

        let validated_addrs = match self
            .resolve_and_validate_target(&target_host, target_port, peer_ip)
            .await
        {
            Ok(addrs) => addrs,
            Err(TargetValidationError::SsrfBlocked(msg)) => {
                let _ = client
                    .write_all(&[0x05, 0x02, 0x00, 0x01, 0, 0, 0, 0, 0, 0])
                    .await;
                return Err(msg);
            }
            Err(TargetValidationError::BadTarget(msg))
            | Err(TargetValidationError::DnsFailed(msg)) => {
                let _ = client
                    .write_all(&[0x05, 0x04, 0x00, 0x01, 0, 0, 0, 0, 0, 0])
                    .await;
                return Err(msg);
            }
        };

        let upstream = match connect_validated_addrs(&validated_addrs).await {
            Ok(s) => s,
            Err(e) => {
                let _ = client
                    .write_all(&[0x05, 0x05, 0x00, 0x01, 0, 0, 0, 0, 0, 0])
                    .await;
                return Err(e);
            }
        };

        let reply = match upstream.local_addr() {
            Ok(SocketAddr::V4(v4)) => {
                let oct = v4.ip().octets();
                let p = v4.port().to_be_bytes();
                vec![0x05, 0x00, 0x00, 0x01, oct[0], oct[1], oct[2], oct[3], p[0], p[1]]
            }
            Ok(SocketAddr::V6(v6)) => {
                let oct = v6.ip().octets();
                let p = v6.port().to_be_bytes();
                let mut out = vec![0x05, 0x00, 0x00, 0x04];
                out.extend_from_slice(&oct);
                out.extend_from_slice(&p);
                out
            }
            Err(_) => vec![0x05, 0x00, 0x00, 0x01, 0, 0, 0, 0, 0, 0],
        };
        client
            .write_all(&reply)
            .await
            .map_err(|e| format!("SOCKS5 success reply failed: {e}"))?;

        Ok((client, upstream))
    }

    // -------------------------------------------------------------------------
    // HTTP CONNECT + Sanitized HTTP Forward Proxy
    // -------------------------------------------------------------------------

    async fn handle_http_proxy(
        self: Arc<Self>,
        client: TcpStream,
        peer_ip: IpAddr,
        require_auth: bool,
        mut cancel_rx: watch::Receiver<u64>,
        start_gen: u64,
    ) -> Result<(), String> {
        let (client, upstream) = tokio::select! {
            _ = wait_cancelled(&mut cancel_rx, start_gen, &self.security) => {
                return Err("HTTP proxy tunnel cancelled".to_string());
            }
            res = self.http_handshake_and_connect(client, peer_ip, require_auth) => res?
        };

        self.relay_bidirectional(client, upstream, cancel_rx, start_gen)
            .await;
        Ok(())
    }

    async fn http_handshake_and_connect(
        &self,
        mut client: TcpStream,
        peer_ip: IpAddr,
        require_auth: bool,
    ) -> Result<(TcpStream, TcpStream), String> {
        let mut buf = Vec::with_capacity(2048);
        let mut tmp = [0u8; 2048];
        let header_end = tokio::time::timeout(Duration::from_secs(15), async {
            loop {
                let n = client
                    .read(&mut tmp)
                    .await
                    .map_err(|e| format!("HTTP proxy read error: {e}"))?;
                if n == 0 {
                    return Err("Client closed before HTTP headers completed".to_string());
                }
                if buf.len() + n > MAX_HTTP_HEADER_BYTES {
                    let _ = write_http_error(
                        &mut client,
                        431,
                        "Request Header Fields Too Large",
                        "Header exceeds 16 KiB cap.",
                    )
                    .await;
                    return Err("HTTP proxy header exceeded 16 KiB".to_string());
                }
                buf.extend_from_slice(&tmp[..n]);
                if let Some(pos) = find_double_crlf(&buf) {
                    return Ok(pos);
                }
            }
        })
        .await
        .map_err(|_| "HTTP proxy header read timeout".to_string())??;

        let header_bytes = &buf[..header_end];
        let leftover_body = &buf[header_end + 4..];
        let header_str = std::str::from_utf8(header_bytes)
            .map_err(|_| "Non-UTF-8 HTTP proxy headers".to_string())?;

        if header_str.contains('\0') {
            let _ = write_http_error(&mut client, 400, "Bad Request", "NUL byte in HTTP headers.").await;
            return Err("NUL byte in HTTP headers".to_string());
        }

        let mut lines = header_str.split("\r\n");
        let request_line = lines.next().unwrap_or("");
        if request_line.contains('\r') || request_line.contains('\n') {
            let _ = write_http_error(&mut client, 400, "Bad Request", "Bare CR/LF in request line.").await;
            return Err("Bare CR/LF in HTTP request line".to_string());
        }
        let mut req_parts = request_line.split_whitespace();
        let method = req_parts.next().unwrap_or("");
        let raw_target = req_parts.next().unwrap_or("");
        let http_version = req_parts.next().unwrap_or("HTTP/1.1");
        if method.is_empty()
            || raw_target.is_empty()
            || req_parts.next().is_some()
            || !matches!(http_version, "HTTP/1.1" | "HTTP/1.0")
            || !is_valid_http_token(method)
        {
            let _ = write_http_error(&mut client, 400, "Bad Request", "Malformed request line.").await;
            return Err("Malformed HTTP proxy request line".to_string());
        }

        let raw_headers: Vec<&str> = lines.collect();
        for line in &raw_headers {
            if line.contains('\0') || line.contains('\r') || line.contains('\n') {
                let _ = write_http_error(
                    &mut client,
                    400,
                    "Bad Request",
                    "Header contains forbidden CR/LF/NUL characters.",
                )
                .await;
                return Err("Header injection attempt rejected".to_string());
            }
        }

        if require_auth {
            let proxy_auth_val = raw_headers.iter().find_map(|line| {
                let (k, v) = line.split_once(':')?;
                if k.trim().eq_ignore_ascii_case("proxy-authorization") {
                    Some(v.trim())
                } else {
                    None
                }
            });

            match proxy_auth_val {
                None => {
                    let _ = write_http_407(&mut client).await;
                    return Err("Missing Proxy-Authorization".to_string());
                }
                Some(auth_hdr) => {
                    let ok = if let Some((user, pass)) = parse_basic_auth(auth_hdr) {
                        self.verify_proxy_credentials(peer_ip, &user, &pass)
                    } else {
                        let _ = self.security.record_auth_failure(peer_ip, "net_bridge_proxy");
                        Err(AuthError::Unauthorized)
                    };
                    match ok {
                        Ok(()) => {}
                        Err(AuthError::RateLimited { .. }) => {
                            let _ = write_http_error(
                                &mut client,
                                429,
                                "Too Many Requests",
                                "Rate limited.",
                            )
                            .await;
                            return Err("Proxy client rate-limited".to_string());
                        }
                        Err(_) => {
                            let _ = write_http_407(&mut client).await;
                            return Err("Invalid Proxy-Authorization".to_string());
                        }
                    }
                }
            }
        }

        if method.eq_ignore_ascii_case("CONNECT") {
            let Ok((host, port_opt)) = parse_authority_strict(raw_target) else {
                let _ = write_http_error(&mut client, 400, "Bad Request", "Invalid CONNECT authority.").await;
                return Err("Invalid CONNECT authority".to_string());
            };
            let port = port_opt.unwrap_or(443);

            let validated_addrs = match self
                .resolve_and_validate_target(&host, port, peer_ip)
                .await
            {
                Ok(a) => a,
                Err(TargetValidationError::SsrfBlocked(msg)) => {
                    let _ = write_http_error(&mut client, 403, "Forbidden", &msg).await;
                    return Err(msg);
                }
                Err(TargetValidationError::BadTarget(msg)) => {
                    let _ = write_http_error(&mut client, 400, "Bad Request", &msg).await;
                    return Err(msg);
                }
                Err(TargetValidationError::DnsFailed(msg)) => {
                    let _ = write_http_error(&mut client, 502, "Bad Gateway", &msg).await;
                    return Err(msg);
                }
            };

            let upstream = match connect_validated_addrs(&validated_addrs).await {
                Ok(s) => s,
                Err(e) => {
                    let _ = write_http_error(&mut client, 502, "Bad Gateway", &e).await;
                    return Err(e);
                }
            };

            client
                .write_all(b"HTTP/1.1 200 Connection Established\r\n\r\n")
                .await
                .map_err(|e| format!("Failed writing CONNECT 200: {e}"))?;

            Ok((client, upstream))
        } else {
            // Sanitized HTTP forward proxy: only `http://`, no `user@host`, strip Proxy-Authorization/Proxy-Connection
            let Ok((host, port, origin_uri)) = parse_http_forward_target(raw_target) else {
                let _ = write_http_error(
                    &mut client,
                    400,
                    "Bad Request",
                    "Only valid http:// absolute-form URIs without userinfo are allowed.",
                )
                .await;
                return Err("Rejected non-http or malformed forward URI".to_string());
            };

            let mut sanitized = String::with_capacity(header_str.len() + 64);
            sanitized.push_str(&format!("{method} {origin_uri} {http_version}\r\n"));
            let mut has_host = false;
            for line in raw_headers {
                if line.is_empty() {
                    continue;
                }
                let Some((k, v)) = line.split_once(':') else {
                    let _ = write_http_error(&mut client, 400, "Bad Request", "Malformed header line.").await;
                    return Err("Malformed HTTP header line".to_string());
                };
                let key = k.trim();
                let val = v.trim();
                if !is_valid_http_token(key)
                    || val.chars().any(|c| c == '\0' || c == '\r' || c == '\n' || (c.is_control() && c != '\t'))
                {
                    let _ = write_http_error(&mut client, 400, "Bad Request", "Invalid header name or value.").await;
                    return Err("Invalid HTTP header name or value".to_string());
                }
                if key.eq_ignore_ascii_case("proxy-authorization")
                    || key.eq_ignore_ascii_case("proxy-connection")
                    || key.eq_ignore_ascii_case("connection")
                {
                    continue;
                }
                if key.eq_ignore_ascii_case("host") {
                    if val.contains('@') {
                        let _ = write_http_error(
                            &mut client,
                            400,
                            "Bad Request",
                            "Malformed Host header.",
                        )
                        .await;
                        return Err("Host header userinfo rejected".to_string());
                    }
                    has_host = true;
                }
                sanitized.push_str(key);
                sanitized.push_str(": ");
                sanitized.push_str(val);
                sanitized.push_str("\r\n");
            }
            if !has_host {
                if port == 80 {
                    sanitized.push_str(&format!("Host: {host}\r\n"));
                } else {
                    sanitized.push_str(&format!("Host: {host}:{port}\r\n"));
                }
            }
            sanitized.push_str("Connection: close\r\n\r\n");

            let validated_addrs = match self
                .resolve_and_validate_target(&host, port, peer_ip)
                .await
            {
                Ok(a) => a,
                Err(TargetValidationError::SsrfBlocked(msg)) => {
                    let _ = write_http_error(&mut client, 403, "Forbidden", &msg).await;
                    return Err(msg);
                }
                Err(TargetValidationError::BadTarget(msg)) => {
                    let _ = write_http_error(&mut client, 400, "Bad Request", &msg).await;
                    return Err(msg);
                }
                Err(TargetValidationError::DnsFailed(msg)) => {
                    let _ = write_http_error(&mut client, 502, "Bad Gateway", &msg).await;
                    return Err(msg);
                }
            };

            let mut upstream = match connect_validated_addrs(&validated_addrs).await {
                Ok(s) => s,
                Err(e) => {
                    let _ = write_http_error(&mut client, 502, "Bad Gateway", &e).await;
                    return Err(e);
                }
            };

            upstream
                .write_all(sanitized.as_bytes())
                .await
                .map_err(|e| format!("Failed sending upstream headers: {e}"))?;
            if !leftover_body.is_empty() {
                upstream
                    .write_all(leftover_body)
                    .await
                    .map_err(|e| format!("Failed sending upstream body prefix: {e}"))?;
                self.total_tx_bytes
                    .fetch_add(leftover_body.len() as u64, Ordering::Relaxed);
            }

            Ok((client, upstream))
        }
    }

    // -------------------------------------------------------------------------
    // Anti-SSRF DNS Resolution & IP Validation
    // -------------------------------------------------------------------------

    async fn resolve_and_validate_target(
        &self,
        host: &str,
        port: u16,
        peer_ip: IpAddr,
    ) -> Result<Vec<SocketAddr>, TargetValidationError> {
        if port == 0 {
            return Err(TargetValidationError::BadTarget(
                "Port 0 is forbidden.".to_string(),
            ));
        }
        let clean_host = host.trim().trim_start_matches('[').trim_end_matches(']');
        if clean_host.is_empty()
            || clean_host.contains('@')
            || clean_host.chars().any(|c| c.is_whitespace() || c.is_control())
        {
            return Err(TargetValidationError::BadTarget(
                "Invalid destination host.".to_string(),
            ));
        }

        if clean_host.eq_ignore_ascii_case("localhost") {
            self.security.audit(
                "NET_BRIDGE_SSRF_BLOCKED",
                Some(peer_ip),
                None,
                &format!("host={clean_host}:{port} reason=localhost"),
            );
            return Err(TargetValidationError::SsrfBlocked(
                "Blocked localhost destination (anti-SSRF).".to_string(),
            ));
        }

        let resolved: Vec<SocketAddr> = tokio::time::timeout(
            Duration::from_secs(6),
            lookup_host((clean_host, port)),
        )
        .await
        .map_err(|_| TargetValidationError::DnsFailed("DNS resolution timed out.".to_string()))?
        .map_err(|e| TargetValidationError::DnsFailed(format!("DNS resolution failed: {e}")))?
        .collect();

        if resolved.is_empty() {
            return Err(TargetValidationError::DnsFailed(
                "DNS returned no addresses.".to_string(),
            ));
        }

        let block_private = self.security.policy().net_bridge.block_private_lan_targets;
        let host_lan_ip = self.security.active_lan_ip();

        for addr in &resolved {
            if let Some(reason) = is_blocked_ssrf_ip(addr.ip(), block_private, host_lan_ip) {
                self.security.audit(
                    "NET_BRIDGE_SSRF_BLOCKED",
                    Some(peer_ip),
                    None,
                    &format!("host={clean_host}:{port} resolved={} reason={reason}", addr.ip()),
                );
                return Err(TargetValidationError::SsrfBlocked(format!(
                    "Blocked destination IP {} ({reason}).",
                    addr.ip()
                )));
            }
        }

        Ok(resolved)
    }

    // -------------------------------------------------------------------------
    // Bidirectional Relay with 60s Idle Timeout & Panic Lock Watch
    // -------------------------------------------------------------------------

    async fn relay_bidirectional(
        self: Arc<Self>,
        client: TcpStream,
        upstream: TcpStream,
        mut cancel_rx: watch::Receiver<u64>,
        start_gen: u64,
    ) {
        let idle_secs = self
            .security
            .policy()
            .net_bridge
            .idle_timeout_secs
            .max(5);
        let idle_dur = Duration::from_secs(idle_secs);

        let mut panic_rx = self.security.subscribe_panic();
        if self.security.is_panic_locked() || !self.is_enabled() || *cancel_rx.borrow() != start_gen {
            return;
        }

        let (mut cr, mut cw) = client.into_split();
        let (mut ur, mut uw) = upstream.into_split();

        let mut c2u_buf = vec![0u8; RELAY_BUF_SIZE];
        let mut u2c_buf = vec![0u8; RELAY_BUF_SIZE];
        let mut c2u_open = true;
        let mut u2c_open = true;

        while c2u_open || u2c_open {
            if self.security.is_panic_locked() {
                break;
            }
            let deadline = tokio::time::sleep(idle_dur);
            tokio::pin!(deadline);

            tokio::select! {
                _ = &mut deadline => {
                    break;
                }
                _ = panic_rx.recv() => {
                    break;
                }
                res = cancel_rx.changed() => {
                    if res.is_err() || *cancel_rx.borrow() != start_gen {
                        break;
                    }
                }
                res = cr.read(&mut c2u_buf), if c2u_open => {
                    match res {
                        Ok(0) => {
                            c2u_open = false;
                            let _ = uw.shutdown().await;
                        }
                        Ok(n) => {
                            if uw.write_all(&c2u_buf[..n]).await.is_err() {
                                break;
                            }
                            self.total_tx_bytes.fetch_add(n as u64, Ordering::Relaxed);
                        }
                        Err(_) => break,
                    }
                }
                res = ur.read(&mut u2c_buf), if u2c_open => {
                    match res {
                        Ok(0) => {
                            u2c_open = false;
                            let _ = cw.shutdown().await;
                        }
                        Ok(n) => {
                            if cw.write_all(&u2c_buf[..n]).await.is_err() {
                                break;
                            }
                            self.total_rx_bytes.fetch_add(n as u64, Ordering::Relaxed);
                        }
                        Err(_) => break,
                    }
                }
            }
        }
    }
}

enum TargetValidationError {
    BadTarget(String),
    SsrfBlocked(String),
    DnsFailed(String),
}

async fn connect_validated_addrs(addrs: &[SocketAddr]) -> Result<TcpStream, String> {
    let mut last_err = String::from("No validated addresses");
    for addr in addrs {
        match tokio::time::timeout(Duration::from_secs(8), TcpStream::connect(*addr)).await {
            Ok(Ok(stream)) => {
                let _ = stream.set_nodelay(true);
                return Ok(stream);
            }
            Ok(Err(e)) => last_err = e.to_string(),
            Err(_) => last_err = "Upstream connect timeout".to_string(),
        }
    }
    Err(format!("Upstream connection failed: {last_err}"))
}

pub fn is_blocked_ssrf_ip(
    ip: IpAddr,
    block_private_lan: bool,
    host_lan_ip: Option<IpAddr>,
) -> Option<&'static str> {
    match ip {
        IpAddr::V4(v4) => is_blocked_ssrf_ipv4(v4, block_private_lan, host_lan_ip),
        IpAddr::V6(v6) => {
            if let Some(v4) = v6.to_ipv4_mapped() {
                return is_blocked_ssrf_ipv4(v4, block_private_lan, host_lan_ip);
            }
            if let Some(v4) = v6.to_ipv4() {
                return is_blocked_ssrf_ipv4(v4, block_private_lan, host_lan_ip);
            }
            is_blocked_ssrf_ipv6(v6, block_private_lan, host_lan_ip)
        }
    }
}

fn is_blocked_ssrf_ipv4(
    v4: Ipv4Addr,
    block_private_lan: bool,
    host_lan_ip: Option<IpAddr>,
) -> Option<&'static str> {
    if Some(IpAddr::V4(v4)) == host_lan_ip {
        return Some("host_lan_ip");
    }
    let [a, b, c, _d] = v4.octets();
    if a == 127 {
        return Some("loopback");
    }
    if a == 0 {
        return Some("unspecified");
    }
    if a == 169 && b == 254 {
        return Some("link_local");
    }
    if (224..=239).contains(&a) {
        return Some("multicast");
    }
    if v4 == Ipv4Addr::BROADCAST {
        return Some("broadcast");
    }
    if a >= 240 {
        return Some("reserved_240");
    }
    if a == 192 && b == 0 && c == 0 {
        return Some("ietf_protocol");
    }
    if (a == 192 && b == 0 && c == 2)
        || (a == 198 && b == 51 && c == 100)
        || (a == 203 && b == 0 && c == 113)
    {
        return Some("documentation");
    }
    if a == 198 && (b == 18 || b == 19) {
        return Some("benchmarking");
    }
    if block_private_lan {
        if validate_rfc1918_ipv4(v4) {
            return Some("rfc1918_private");
        }
        if a == 100 && (64..=127).contains(&b) {
            return Some("cgnat");
        }
    }
    None
}

fn is_blocked_ssrf_ipv6(
    v6: Ipv6Addr,
    block_private_lan: bool,
    host_lan_ip: Option<IpAddr>,
) -> Option<&'static str> {
    if Some(IpAddr::V6(v6)) == host_lan_ip {
        return Some("host_lan_ip");
    }
    if v6.is_loopback() {
        return Some("ipv6_loopback");
    }
    if v6.is_unspecified() {
        return Some("ipv6_unspecified");
    }
    if v6.is_multicast() {
        return Some("ipv6_multicast");
    }
    let segs = v6.segments();
    if (segs[0] & 0xffc0) == 0xfe80 {
        return Some("ipv6_link_local");
    }
    if segs[0] == 0x0064 && segs[1] == 0xff9b && segs[2] == 0 && segs[3] == 0 && segs[4] == 0 && segs[5] == 0 {
        return Some("nat64_well_known");
    }
    if segs[0] == 0x0064 && segs[1] == 0xff9b && segs[2] == 0x0001 {
        return Some("nat64_local");
    }
    if segs[0] == 0x2002 {
        return Some("6to4");
    }
    if segs[0] == 0x2001 && segs[1] == 0x0000 {
        return Some("teredo");
    }
    if segs[0] == 0x2001 && segs[1] == 0x0db8 {
        return Some("ipv6_documentation");
    }
    if block_private_lan && (segs[0] & 0xfe00) == 0xfc00 {
        return Some("ipv6_ula");
    }
    None
}

fn find_double_crlf(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

fn is_valid_http_token(s: &str) -> bool {
    !s.is_empty()
        && s.bytes().all(|b| {
            matches!(
                b,
                b'!' | b'#' | b'$' | b'%' | b'&' | b'\'' | b'*' | b'+' | b'-' | b'.' | b'^' | b'_'
                    | b'`' | b'|' | b'~' | b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z'
            )
        })
}

async fn wait_cancelled(
    cancel_rx: &mut watch::Receiver<u64>,
    start_gen: u64,
    security: &SecurityManager,
) {
    let mut panic_rx = security.subscribe_panic();
    if security.is_panic_locked() || *cancel_rx.borrow() != start_gen {
        return;
    }
    loop {
        tokio::select! {
            _ = panic_rx.recv() => return,
            res = cancel_rx.changed() => {
                if res.is_err() || security.is_panic_locked() || *cancel_rx.borrow() != start_gen {
                    return;
                }
            }
        }
    }
}

fn parse_authority_strict(raw: &str) -> Result<(String, Option<u16>), ()> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.contains('@')
        || trimmed.contains('/')
        || trimmed.contains('?')
        || trimmed.contains('#')
        || trimmed.chars().any(|c| c.is_whitespace() || c.is_control())
    {
        return Err(());
    }

    if let Some(rest) = trimmed.strip_prefix('[') {
        let close = rest.find(']').ok_or(())?;
        let host = &rest[..close];
        if host.is_empty() {
            return Err(());
        }
        let after = &rest[close + 1..];
        if after.is_empty() {
            return Ok((host.to_string(), None));
        }
        let port_str = after.strip_prefix(':').ok_or(())?;
        let port = port_str.parse::<u16>().map_err(|_| ())?;
        if port == 0 {
            return Err(());
        }
        return Ok((host.to_string(), Some(port)));
    }

    if let Some((host, port_str)) = trimmed.rsplit_once(':') {
        if host.is_empty() || host.contains(':') {
            return Err(());
        }
        let port = port_str.parse::<u16>().map_err(|_| ())?;
        if port == 0 {
            return Err(());
        }
        return Ok((host.to_string(), Some(port)));
    }

    Ok((trimmed.to_string(), None))
}

fn parse_http_forward_target(raw: &str) -> Result<(String, u16, String), ()> {
    if raw.len() < 8 {
        return Err(());
    }
    let (scheme, rest) = raw.split_at(7);
    if !scheme.eq_ignore_ascii_case("http://") {
        return Err(());
    }
    if rest.is_empty() {
        return Err(());
    }
    let (authority, path_and_query) = match rest.find(['/', '?', '#']) {
        Some(idx) => {
            let auth = &rest[..idx];
            let pq = &rest[idx..];
            let origin = if pq.starts_with('?') {
                format!("/{pq}")
            } else if let Some(hash_idx) = pq.find('#') {
                pq[..hash_idx].to_string()
            } else {
                pq.to_string()
            };
            let origin_clean = if origin.is_empty() {
                "/".to_string()
            } else {
                origin
            };
            (auth, origin_clean)
        }
        None => (rest, "/".to_string()),
    };

    let (host, port_opt) = parse_authority_strict(authority)?;
    let port = port_opt.unwrap_or(80);
    Ok((host, port, path_and_query))
}

fn parse_basic_auth(header_val: &str) -> Option<(String, String)> {
    let mut parts = header_val.trim().splitn(2, char::is_whitespace);
    let scheme = parts.next()?.trim();
    let encoded = parts.next()?.trim();
    if !scheme.eq_ignore_ascii_case("basic") || encoded.is_empty() {
        return None;
    }
    let decoded = decode_base64(encoded)?;
    let decoded_str = String::from_utf8(decoded).ok()?;
    let (user, pass) = decoded_str.split_once(':')?;
    Some((user.to_string(), pass.to_string()))
}

/// Small pure-Rust Base64 decoder (RFC 4648) without adding external crate dependencies.
fn decode_base64(input: &str) -> Option<Vec<u8>> {
    let clean: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if clean.is_empty() || clean.len() % 4 != 0 {
        return None;
    }
    let mut out = Vec::with_capacity((clean.len() / 4) * 3);
    for (idx, chunk) in clean.chunks_exact(4).enumerate() {
        let is_last = idx + 1 == clean.len() / 4;
        let a = b64_val(chunk[0])?;
        let b = b64_val(chunk[1])?;
        let c_pad = chunk[2] == b'=';
        let d_pad = chunk[3] == b'=';
        if (c_pad || d_pad) && !is_last {
            return None;
        }
        if c_pad && !d_pad {
            return None;
        }
        out.push((a << 2) | (b >> 4));
        if !c_pad {
            let c = b64_val(chunk[2])?;
            out.push((b << 4) | (c >> 2));
            if !d_pad {
                let d = b64_val(chunk[3])?;
                out.push((c << 6) | d);
            }
        }
    }
    Some(out)
}

fn b64_val(b: u8) -> Option<u8> {
    match b {
        b'A'..=b'Z' => Some(b - b'A'),
        b'a'..=b'z' => Some(b - b'a' + 26),
        b'0'..=b'9' => Some(b - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    }
}

async fn write_http_407(stream: &mut TcpStream) -> Result<(), std::io::Error> {
    let body = "Proxy authentication required.";
    let resp = format!(
        "HTTP/1.1 407 Proxy Authentication Required\r\nProxy-Authenticate: Basic realm=\"Jisr Net-Bridge\"\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(resp.as_bytes()).await
}

async fn write_http_error(
    stream: &mut TcpStream,
    code: u16,
    reason: &str,
    body: &str,
) -> Result<(), std::io::Error> {
    let resp = format!(
        "HTTP/1.1 {code} {reason}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    stream.write_all(resp.as_bytes()).await
}

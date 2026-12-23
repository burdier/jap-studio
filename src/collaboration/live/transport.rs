//! One logical room survives multiple authenticated QUIC streams. Only the first
//! join installs a snapshot. Both sequence spaces survive transport replacement.
use super::*;
use iroh::{EndpointId, endpoint::ConnectionError};
use std::collections::VecDeque;
use tokio::{
    sync::watch,
    time::{sleep, timeout},
};

const ACK: u16 = u16::MAX - 2;
const LEFT: u32 = 42;
const RETRY: Duration = Duration::from_millis(250);
const HANDSHAKE: Duration = Duration::from_secs(12);

struct Link {
    endpoint: Endpoint,
    invitation: Invitation,
    initial: Option<(Vec<u8>, Vec<SharedAsset>)>,
    peer: Option<EndpointId>,
    initialized: bool,
}

impl Link {
    async fn new(origin: Option<u64>, start: Start, events: &mpsc::Sender<Event>) -> Result<Self> {
        match start {
            Start::Share { updates, assets } => {
                let origin = origin.ok_or("Missing session origin")?;
                if updates.is_empty()
                    || updates.len() > MAX_UPDATES
                    || assets.len() > MAX_INITIAL_ASSETS
                {
                    return Err("Project exceeds live sharing limits".into());
                }
                let route = if cfg!(test) {
                    Route::Direct
                } else {
                    Route::Auto
                };
                let endpoint = bind_endpoint(route, None, false, PROTOCOL).await?;
                if route == Route::Auto {
                    let _ = timeout(Duration::from_secs(5), endpoint.online()).await;
                }
                let mut addr = endpoint.addr();
                for bound in endpoint
                    .bound_sockets()
                    .into_iter()
                    .filter(SocketAddr::is_ipv4)
                {
                    addr = addr.with_ip_addr((Ipv4Addr::LOCALHOST, bound.port()).into());
                }
                let invitation = Invitation {
                    addr,
                    route,
                    origin,
                    token: SecretKey::generate().to_bytes(),
                };
                events
                    .send(Event::Invitation(format!(
                        "{INVITE_PREFIX}{}",
                        invitation.encode()?
                    )))
                    .await?;
                Ok(Self {
                    endpoint,
                    invitation,
                    initial: Some((updates, assets)),
                    peer: None,
                    initialized: false,
                })
            }
            Start::Join(code) => {
                let code = code
                    .trim()
                    .strip_prefix(INVITE_PREFIX)
                    .ok_or("Use a new invitation from Jap Studio 0.14.2 or later")?;
                let invitation = Invitation::decode(code)?;
                events.send(Event::Origin(invitation.origin)).await?;
                let endpoint = bind_endpoint(
                    invitation.route,
                    invitation.addr.relay_urls().next().cloned(),
                    false,
                    PROTOCOL,
                )
                .await?;
                Ok(Self {
                    endpoint,
                    invitation,
                    initial: None,
                    peer: None,
                    initialized: false,
                })
            }
        }
    }

    async fn open(
        &mut self,
        events: &mpsc::Sender<Event>,
    ) -> Result<(Connection, SendStream, RecvStream)> {
        if let Some((updates, assets)) = &mut self.initial {
            let incoming = self.endpoint.accept().await.ok_or("Session closed")?;
            let connection = timeout(HANDSHAKE, incoming.into_future()).await??;
            let remote = connection.remote_id();
            if self.peer.is_some_and(|id| id != remote) {
                return Err("This session already has a guest".into());
            }
            let (mut send, mut recv, resumed) = timeout(HANDSHAKE, async {
                let (send, mut recv) = connection.accept_bi().await?;
                let mut hello = [0; 33];
                recv.read_exact(&mut hello).await?;
                if (self.initialized && hello[32] != 1)
                    || hello[..32] != self.invitation.token
                    || hello[32] > 1
                    || (hello[32] == 1 && self.peer.is_none())
                {
                    return Err("Invalid session handshake".into());
                }
                Ok::<_, Box<dyn std::error::Error + Send + Sync>>((send, recv, hello[32] == 1))
            })
            .await??;
            self.peer = Some(remote);
            send.write_all(&[u8::from(resumed)]).await?;
            if !resumed {
                send.write_all(&(assets.len() as u32).to_be_bytes()).await?;
                for asset in assets.iter() {
                    send_asset(&mut send, asset).await?;
                }
                send_updates(&mut send, updates).await?;
            }
            let mut ready = [0];
            recv.read_exact(&mut ready).await?;
            if ready != [1] {
                return Err("Invalid guest confirmation".into());
            }
            // The authenticated guest has committed the initial event to its queue.
            *assets = Vec::new();
            *updates = Vec::new();
            self.initialized = true;
            Ok((connection, send, recv))
        } else {
            let connection = timeout(
                HANDSHAKE,
                self.endpoint
                    .connect(self.invitation.addr.clone(), PROTOCOL),
            )
            .await??;
            let (mut send, mut recv) = connection.open_bi().await?;
            send.write_all(&self.invitation.token).await?;
            send.write_all(&[u8::from(self.initialized)]).await?;
            let mut status = [0];
            timeout(HANDSHAKE, recv.read_exact(&mut status)).await??;
            if status != [u8::from(self.initialized)] {
                return Err("Session state mismatch".into());
            }
            if !self.initialized {
                let mut n = [0; 4];
                recv.read_exact(&mut n).await?;
                let count = u32::from_be_bytes(n) as usize;
                if count > MAX_INITIAL_ASSETS {
                    return Err("Too many initial audio files".into());
                }
                for _ in 0..count {
                    events
                        .send(Event::Asset(receive_asset(&mut recv).await?))
                        .await?;
                }
                events
                    .send(Event::Initial(receive_updates(&mut recv).await?))
                    .await?;
                self.initialized = true;
            }
            send.write_all(&[1]).await?;
            Ok((connection, send, recv))
        }
    }
}

pub(super) async fn session(
    origin: Option<u64>,
    start: Start,
    mut incoming: mpsc::Receiver<Packet>,
    events: &mpsc::Sender<Event>,
    mut stop: oneshot::Receiver<()>,
    #[cfg(test)] mut network: watch::Receiver<bool>,
    #[cfg(test)] interrupt: std::sync::Arc<std::sync::atomic::AtomicBool>,
) -> Result<()> {
    let mut link = Link::new(origin, start, events).await?;
    let mut journal = Journal {
        #[cfg(test)]
        interrupt,
        ..Default::default()
    };
    let mut backoff = RETRY;
    let first = tokio::time::Instant::now() + Duration::from_secs(120);
    let mut connected_once = false;
    loop {
        #[cfg(test)]
        if *network.borrow_and_update() {
            tokio::select! { _ = &mut stop => break, _ = network.changed() => continue }
        }
        let attempt = tokio::select! {
            _ = &mut stop => break,
            _ = tokio::time::sleep_until(first), if !connected_once => return Err("Invitation timed out".into()),
            attempt = link.open(events) => attempt,
        };
        if let Ok((connection, mut send, mut recv)) = attempt {
            connected_once = true;
            events.send(Event::Connected).await?;
            let run = journal.exchange(&mut send, &mut recv, &mut incoming, events);
            tokio::select! {
                biased;
                _ = &mut stop => {
                    connection.close(LEFT.into(), b"left");
                    break;
                }
                _ = async {
                    #[cfg(test)] let _ = network.changed().await;
                    #[cfg(not(test))] std::future::pending::<()>().await;
                } => { connection.close(1u32.into(), b"test outage"); }
                result = run => {
                    if matches!(connection.close_reason(), Some(ConnectionError::ApplicationClosed(c)) if c.error_code == LEFT.into()) {
                        break;
                    }
                    if result.is_ok() { connection.close(LEFT.into(), b"left"); break; }
                    connection.close(1u32.into(), b"resume");
                }
            }
            events.send(Event::Reconnecting).await?;
            backoff = RETRY;
        }
        tokio::select! { _ = &mut stop => break, _ = sleep(backoff) => {} }
        backoff = (backoff * 2).min(Duration::from_secs(5));
    }
    link.endpoint.close().await;
    Ok(())
}

#[derive(Default)]
struct Journal {
    #[cfg(test)]
    interrupt: std::sync::Arc<std::sync::atomic::AtomicBool>,
    received: u64,
    sent: u64,
    pending: VecDeque<(u64, Packet)>,
}

impl Journal {
    async fn exchange(
        &mut self,
        send: &mut SendStream,
        recv: &mut RecvStream,
        incoming: &mut mpsc::Receiver<Packet>,
        events: &mpsc::Sender<Event>,
    ) -> Result<()> {
        let Self {
            received,
            sent,
            pending,
            #[cfg(test)]
            interrupt,
        } = self;
        // Cumulative acknowledgements coalesce even while an asset blocks the writer.
        let (confirm, mut confirmed) = watch::channel(*received);
        let (release, mut released) = watch::channel(0_u64);
        let reader = async {
            loop {
                let mut header = [0; 10];
                recv.read_exact(&mut header).await?;
                let seq = u64::from_be_bytes(header[..8].try_into().unwrap());
                let kind = u16::from_be_bytes([header[8], header[9]]);
                if kind == ACK {
                    release.send_replace(seq);
                    continue;
                }
                if (kind == 0) != (seq == 0) || seq > *received + 1 {
                    return Err("Invalid session sequence".into());
                }
                let packet = read_packet(recv, kind).await?;
                if seq == 0 {
                    // Never let a stale cursor delay a document change.
                    let _ = events.try_send(Event::Packet(packet));
                    continue;
                }
                if seq > *received {
                    events.send(Event::Packet(packet)).await?;
                    *received = seq;
                    #[cfg(test)]
                    if interrupt.swap(false, std::sync::atomic::Ordering::Relaxed) {
                        return Err("Injected loss before ACK".into());
                    }
                }
                confirm.send_replace(*received);
            }
        };
        let writer = async {
            for (seq, packet) in pending.iter() {
                write_packet(send, *seq, packet).await?;
            }
            let mut heartbeat = tokio::time::interval(Duration::from_secs(3));
            loop {
                tokio::select! {
                    _ = released.changed() => {
                        let ack = *released.borrow_and_update();
                        if ack > *sent { return Err("Invalid session acknowledgement".into()); }
                        while pending.front().is_some_and(|(seq,_)| *seq <= ack) { pending.pop_front(); }
                        continue;
                    }
                    _ = confirmed.changed() => {}
                    _ = heartbeat.tick() => {}
                    packet = incoming.recv(), if pending.len() < 32 => {
                        let Some(packet) = packet else { return Ok(()); };
                        if matches!(packet, Packet::Presence(_)) {
                            write_packet(send, 0, &packet).await?;
                        } else {
                            // Persist before the first await, including a partial write.
                            *sent += 1;
                            pending.push_back((*sent, packet));
                            write_packet(send, *sent, &pending.back().unwrap().1).await?;
                        }
                        continue;
                    }
                }
                let ack = *confirmed.borrow_and_update();
                send.write_all(&ack.to_be_bytes()).await?;
                send.write_all(&ACK.to_be_bytes()).await?;
            }
        };
        tokio::select! { result = reader => result, result = writer => result }
    }
}

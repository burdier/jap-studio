//! Two-peer Iroh session with Loro operations grouped by revision.
use super::{Invitation, MAX_UPDATES, Result, Route, bind_endpoint, receive_updates, send_updates};
use iroh::{
    Endpoint, SecretKey,
    endpoint::{Connection, RecvStream, SendStream},
};
use std::{
    net::{Ipv4Addr, SocketAddr},
    time::Duration,
};
use tokio::sync::{mpsc, oneshot};

const PROTOCOL: &[u8] = b"hay/collab/live/5";
const INVITE_PREFIX: &str = "hay-live:";
const QUEUE: usize = 256;
const MAX_FRONTIERS: usize = 4096;
const FORCE_SYNC_FRAME: u16 = u16::MAX - 1;
const ASSET_FRAME: u16 = u16::MAX;
const MAX_ASSET_KEY: usize = 4096;
pub(crate) const MAX_ASSET_BYTES: usize = 32 * 1024 * 1024;
const MAX_INITIAL_ASSETS: usize = 128;

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct Presence {
    pub alias: String,
    pub activity: String,
    pub clip: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<NotePresence>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drum_step: Option<DrumStepPresence>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub band_cut: Option<BandCutPresence>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct BandCutPresence {
    pub track: u32,
    pub crossover: u64,
    pub from_hz: u16,
    pub hz: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct DrumStepPresence {
    pub pattern: u32,
    pub piece: u32,
    pub tick: i64,
    pub pitch: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct NotePresence {
    pub id: u64,
    pub start: i64,
    pub duration: i64,
    pub pitch: u8,
}

pub(crate) fn display_text(value: &str, limit: usize) -> String {
    value
        .trim()
        .chars()
        .filter(|c| {
            !c.is_control() && !matches!(*c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        })
        .take(limit)
        .collect()
}

#[derive(Clone)]
pub(crate) struct SharedAsset {
    pub key: String,
    pub bytes: Vec<u8>,
}

pub(crate) enum Packet {
    Presence(Presence),
    Asset(SharedAsset),
    ForceSync(Vec<u8>),
    Changes { base: Vec<u8>, bytes: Vec<u8> },
}

pub(crate) enum Event {
    Invitation(String),
    Origin(u64),
    Asset(SharedAsset),
    Initial(Vec<u8>),
    Connected,
    Packet(Packet),
    Ended(String),
}

pub(crate) enum Start {
    Share {
        updates: Vec<u8>,
        assets: Vec<SharedAsset>,
    },
    Join(String),
}

pub(crate) struct Room {
    outgoing: mpsc::Sender<Packet>,
    _stop: oneshot::Sender<()>,
}

impl Room {
    pub fn start(origin: Option<u64>, start: Start) -> Result<(Self, mpsc::Receiver<Event>)> {
        let (outgoing, inbox) = mpsc::channel(QUEUE);
        let (events, receiver) = mpsc::channel(QUEUE);
        let (stop, canceled) = oneshot::channel();
        std::thread::Builder::new()
            .name("hay-collaboration".into())
            .spawn(move || {
                let result = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map(|runtime| {
                        runtime.block_on(async {
                            tokio::select! {
                                result = session(origin, start, inbox, &events) => result,
                                _ = canceled => Ok(()),
                            }
                        })
                    });
                let message = match result {
                    Ok(Ok(())) => "Shared session closed".into(),
                    Ok(Err(error)) => format!("Collaboration: {error}"),
                    Err(error) => format!("Collaboration: {error}"),
                };
                let _ = events.blocking_send(Event::Ended(message));
            })?;
        Ok((
            Self {
                outgoing,
                _stop: stop,
            },
            receiver,
        ))
    }

    pub fn send(&self, packet: Packet) -> std::result::Result<(), String> {
        if matches!(&packet, Packet::Changes { base, bytes }
            if base.len() > MAX_FRONTIERS || bytes.len() > MAX_UPDATES)
        {
            return Err("Change exceeds the size allowed by the session".into());
        }
        if matches!(&packet, Packet::ForceSync(bytes) if bytes.len() > MAX_UPDATES) {
            return Err("Sync exceeds 16 MiB of Loro operations".into());
        }
        if matches!(&packet, Packet::Asset(asset)
            if asset.key.is_empty()
                || asset.key.len() > MAX_ASSET_KEY
                || asset.bytes.len() > MAX_ASSET_BYTES)
        {
            return Err("Audio file exceeds 32 MiB or has an invalid path".into());
        }
        self.outgoing
            .try_send(packet)
            .map_err(|_| "Sending changes was interrupted".into())
    }
}

async fn session(
    origin: Option<u64>,
    start: Start,
    incoming: mpsc::Receiver<Packet>,
    events: &mpsc::Sender<Event>,
) -> Result<()> {
    let (endpoint, connection, mut send, mut recv) =
        tokio::time::timeout(Duration::from_secs(120), connect(origin, start, events))
            .await
            .map_err(|_| "Invitation timed out")??;
    let result = exchange(&mut send, &mut recv, incoming, events).await;
    let disconnected = connection.close_reason().is_some();
    endpoint.close().await;
    if disconnected {
        return Ok(());
    }
    result
}

async fn connect(
    origin: Option<u64>,
    start: Start,
    events: &mpsc::Sender<Event>,
) -> Result<(Endpoint, Connection, SendStream, RecvStream)> {
    let (endpoint, connection, send, recv) = match start {
        Start::Share { updates, assets } => {
            let origin = origin.ok_or("Missing session origin")?;
            if updates.len() > MAX_UPDATES {
                return Err("Project exceeds 16 MiB of Loro operations".into());
            }
            if assets.len() > MAX_INITIAL_ASSETS {
                return Err("Project exceeds the maximum number of initial audio files".into());
            }
            let endpoint = bind_endpoint(Route::Auto, None, false, PROTOCOL).await?;
            // Publish the relay route when available and preserve local access without Internet.
            let _ = tokio::time::timeout(Duration::from_secs(5), endpoint.online()).await;
            let mut addr = endpoint.addr();
            for bound in endpoint
                .bound_sockets()
                .into_iter()
                .filter(SocketAddr::is_ipv4)
            {
                addr = addr.with_ip_addr((Ipv4Addr::LOCALHOST, bound.port()).into());
            }
            let token = SecretKey::generate().to_bytes();
            let invite = Invitation {
                addr,
                route: Route::Auto,
                origin,
                token,
            };
            events
                .send(Event::Invitation(format!(
                    "{INVITE_PREFIX}{}",
                    invite.encode()?
                )))
                .await?;
            let connection = endpoint.accept().await.ok_or("Session closed")?.await?;
            let (mut send, mut recv) = connection.accept_bi().await?;
            let mut supplied = [0; 32];
            recv.read_exact(&mut supplied).await?;
            if supplied != token {
                return Err("Invitation does not authorize this connection".into());
            }
            send.write_all(&(assets.len() as u32).to_be_bytes()).await?;
            for asset in &assets {
                send_asset(&mut send, asset).await?;
            }
            send_updates(&mut send, &updates).await?;
            (endpoint, connection, send, recv)
        }
        Start::Join(code) => {
            let code = code
                .trim()
                .strip_prefix(INVITE_PREFIX)
                .ok_or("Copy a Jap Studio session invitation")?;
            let invite = Invitation::decode(code)?;
            // The origin travels in the token, allowing peers to join without a prior .loro copy.
            events.send(Event::Origin(invite.origin)).await?;
            let endpoint = bind_endpoint(
                Route::Auto,
                invite.addr.relay_urls().next().cloned(),
                false,
                PROTOCOL,
            )
            .await?;
            let connection = endpoint.connect(invite.addr, PROTOCOL).await?;
            let (mut send, mut recv) = connection.open_bi().await?;
            send.write_all(&invite.token).await?;
            let mut count_buf = [0; 4];
            recv.read_exact(&mut count_buf).await?;
            let count = u32::from_be_bytes(count_buf) as usize;
            if count > MAX_INITIAL_ASSETS {
                return Err("Too many initial audio files".into());
            }
            for _ in 0..count {
                let asset = receive_asset(&mut recv).await?;
                events.send(Event::Asset(asset)).await?;
            }
            let bytes = receive_updates(&mut recv).await?;
            events.send(Event::Initial(bytes)).await?;
            (endpoint, connection, send, recv)
        }
    };
    // The same stream stays open for subsequent changes in both directions.
    events.send(Event::Connected).await?;
    Ok((endpoint, connection, send, recv))
}

async fn exchange(
    send: &mut SendStream,
    recv: &mut RecvStream,
    mut incoming: mpsc::Receiver<Packet>,
    events: &mpsc::Sender<Event>,
) -> Result<()> {
    // read_exact can be left partway through a message. Keep a single read running until finished.
    let reader = async {
        loop {
            let mut length = [0; 2];
            recv.read_exact(&mut length).await?;
            let length = usize::from(u16::from_be_bytes(length));
            if length == 0 {
                let mut n = [0; 2];
                recv.read_exact(&mut n).await?;
                let n = usize::from(u16::from_be_bytes(n));
                if n == 0 || n > 2048 {
                    return Err("Invalid presence".into());
                }
                let mut data = vec![0; n];
                recv.read_exact(&mut data).await?;
                let mut presence: Presence = serde_json::from_slice(&data)?;
                presence.alias = display_text(&presence.alias, 36);
                presence.activity = display_text(&presence.activity, 96);
                if presence.alias.is_empty() {
                    return Err("Empty collaborator name".into());
                }
                events
                    .send(Event::Packet(Packet::Presence(presence)))
                    .await?;
                continue;
            }
            if length == usize::from(FORCE_SYNC_FRAME) {
                let bytes = receive_updates(recv).await?;
                events.send(Event::Packet(Packet::ForceSync(bytes))).await?;
                continue;
            }
            if length == usize::from(ASSET_FRAME) {
                let asset = receive_asset(recv).await?;
                events.send(Event::Packet(Packet::Asset(asset))).await?;
                continue;
            }
            if length > MAX_FRONTIERS {
                return Err("Invalid collaboration version".into());
            }
            let mut base = vec![0; length];
            recv.read_exact(&mut base).await?;
            let bytes = receive_updates(recv).await?;
            events
                .send(Event::Packet(Packet::Changes { base, bytes }))
                .await?;
        }
    };
    let writer = async {
        while let Some(packet) = incoming.recv().await {
            match packet {
                Packet::Presence(presence) => {
                    let data = serde_json::to_vec(&presence)?;
                    send.write_all(&[0, 0]).await?;
                    send.write_all(&(data.len() as u16).to_be_bytes()).await?;
                    send.write_all(&data).await?;
                }
                Packet::Asset(asset) => {
                    send.write_all(&ASSET_FRAME.to_be_bytes()).await?;
                    send_asset(send, &asset).await?;
                }
                Packet::ForceSync(bytes) => {
                    send.write_all(&FORCE_SYNC_FRAME.to_be_bytes()).await?;
                    send_updates(send, &bytes).await?;
                }
                Packet::Changes { base, bytes } => {
                    send.write_all(&(base.len() as u16).to_be_bytes()).await?;
                    send.write_all(&base).await?;
                    send_updates(send, &bytes).await?;
                }
            }
        }
        Ok(())
    };
    tokio::select! { result = reader => result, result = writer => result }
}

async fn send_asset(send: &mut SendStream, asset: &SharedAsset) -> Result<()> {
    if asset.key.is_empty()
        || asset.key.len() > MAX_ASSET_KEY
        || asset.bytes.len() > MAX_ASSET_BYTES
    {
        return Err("Audio file is invalid or too large for P2P".into());
    }
    let key_bytes = asset.key.as_bytes();
    send.write_all(&(key_bytes.len() as u16).to_be_bytes())
        .await?;
    send.write_all(key_bytes).await?;
    send.write_all(&(asset.bytes.len() as u32).to_be_bytes())
        .await?;
    send.write_all(&asset.bytes).await?;
    Ok(())
}

async fn receive_asset(recv: &mut RecvStream) -> Result<SharedAsset> {
    let mut klen = [0; 2];
    recv.read_exact(&mut klen).await?;
    let klen = usize::from(u16::from_be_bytes(klen));
    if klen == 0 || klen > MAX_ASSET_KEY {
        return Err("Invalid audio file key".into());
    }
    let mut key_buf = vec![0; klen];
    recv.read_exact(&mut key_buf).await?;
    let key = String::from_utf8(key_buf)?;
    let mut blen = [0; 4];
    recv.read_exact(&mut blen).await?;
    let blen = u32::from_be_bytes(blen) as usize;
    if blen > MAX_ASSET_BYTES {
        return Err("Received audio file exceeds 32 MiB".into());
    }
    let mut bytes = vec![0; blen];
    recv.read_exact(&mut bytes).await?;
    Ok(SharedAsset { key, bytes })
}

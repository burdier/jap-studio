//! Two-peer Iroh session with Loro operations grouped by revision.
mod transport;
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

const PROTOCOL: &[u8] = b"hay/collab/live/6";
pub(crate) const INVITE_PREFIX: &str = "hay-live6:";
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
    Reconnecting,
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
    #[cfg(test)]
    pub(crate) interrupt_ack: std::sync::Arc<std::sync::atomic::AtomicBool>,
    #[cfg(test)]
    pub(crate) offline: tokio::sync::watch::Sender<bool>,
}

impl Room {
    pub fn start(origin: Option<u64>, start: Start) -> Result<(Self, mpsc::Receiver<Event>)> {
        let (outgoing, inbox) = mpsc::channel(QUEUE);
        let (events, receiver) = mpsc::channel(QUEUE);
        #[cfg(test)]
        let (offline, network) = tokio::sync::watch::channel(false);
        #[cfg(test)]
        let interrupt_ack = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        #[cfg(test)]
        let interrupt = interrupt_ack.clone();
        let (stop, canceled) = oneshot::channel();
        std::thread::Builder::new()
            .name("hay-collaboration".into())
            .spawn(move || {
                let result = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map(|runtime| {
                        runtime.block_on(async {
                            transport::session(
                                origin,
                                start,
                                inbox,
                                &events,
                                canceled,
                                #[cfg(test)]
                                network,
                                #[cfg(test)]
                                interrupt,
                            )
                            .await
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
                #[cfg(test)]
                offline,
                #[cfg(test)]
                interrupt_ack,
            },
            receiver,
        ))
    }

    pub fn available(&self) -> usize {
        self.outgoing.capacity()
    }

    pub fn send(&self, packet: Packet) -> std::result::Result<(), String> {
        if matches!(&packet, Packet::Changes { base, bytes }
            if base.is_empty() || bytes.is_empty() || base.len() > MAX_FRONTIERS || bytes.len() > MAX_UPDATES)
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

// One complete frame at a time. Never cancel a partial read to service a write.
async fn read_packet(recv: &mut RecvStream, kind: u16) -> Result<Packet> {
    match kind {
        0 => {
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
            Ok(Packet::Presence(presence))
        }
        FORCE_SYNC_FRAME => Ok(Packet::ForceSync(receive_updates(recv).await?)),
        ASSET_FRAME => Ok(Packet::Asset(receive_asset(recv).await?)),
        n if usize::from(n) <= MAX_FRONTIERS => {
            let mut base = vec![0; usize::from(n)];
            recv.read_exact(&mut base).await?;
            Ok(Packet::Changes {
                base,
                bytes: receive_updates(recv).await?,
            })
        }
        _ => Err("Invalid collaboration version".into()),
    }
}

async fn write_packet(send: &mut SendStream, seq: u64, packet: &Packet) -> Result<()> {
    send.write_all(&seq.to_be_bytes()).await?;
    match packet {
        Packet::Presence(presence) => {
            let data = serde_json::to_vec(presence)?;
            send.write_all(&[0, 0]).await?;
            send.write_all(&(data.len() as u16).to_be_bytes()).await?;
            send.write_all(&data).await?;
        }
        Packet::Asset(asset) => {
            send.write_all(&ASSET_FRAME.to_be_bytes()).await?;
            send_asset(send, asset).await?;
        }
        Packet::ForceSync(bytes) => {
            send.write_all(&FORCE_SYNC_FRAME.to_be_bytes()).await?;
            send_updates(send, bytes).await?;
        }
        Packet::Changes { base, bytes } => {
            send.write_all(&(base.len() as u16).to_be_bytes()).await?;
            send.write_all(base).await?;
            send_updates(send, bytes).await?;
        }
    }
    Ok(())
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

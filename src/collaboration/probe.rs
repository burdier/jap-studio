//! Targeted probe that launches two processes of the same binary and verifies both copies.

use super::{Result, Route};
use elevate::{
    musical::{
        drums::DrumSession,
        time::Tick,
        track::{Track, TrackKind},
    },
    project::ProjectDoc,
};
use iroh::RelayUrl;
use std::{
    env, fs,
    io::{BufRead, BufReader, Read},
    path::Path,
    process::{Command, Stdio},
};

pub(super) fn run(folder: &Path, route: Route, url: Option<RelayUrl>) -> Result<()> {
    let mode = match route {
        Route::Direct => "direct",
        Route::Relay => "relay",
        Route::Auto => return Err("Probe requires direct or relay".into()),
    };
    fs::create_dir(folder)?;
    let host_path = folder.join("anfitrion.loro");
    let guest_path = folder.join("invitado.loro");

    let track = Track::new("Mix", TrackKind::Audio);
    let mut drums = DrumSession::default();
    let hat = drums.kit.add_sample("HiHat.wav".into())?;
    let base = ProjectDoc::from_tracks("P2P Probe", std::slice::from_ref(&track))?;
    base.set_track_level(track.id, 75)?;
    base.set_drum_session(&drums)?;
    let bytes = base.snapshot()?;
    let host_doc = ProjectDoc::import(&bytes)?;
    let guest_doc = ProjectDoc::import(&bytes)?;

    drums
        .active_pattern_mut()
        .notes
        .add_note(hat, Tick(240), Tick(120), 36, 93)?;
    host_doc.set_drum_session(&drums)?;
    host_doc.save(&host_path)?;
    guest_doc.set_track_level(track.id, 53)?;
    guest_doc.save(&guest_path)?;

    let exe = env::current_exe()?;
    let mut share = Command::new(&exe);
    share.args(["--collab", "share"]).arg(&host_path).arg(mode);
    if let Some(url) = url {
        share.arg(url.to_string());
    }
    let mut host = share.stdout(Stdio::piped()).spawn()?;
    let exchanged = (|| -> Result<(String, String)> {
        let mut output = BufReader::new(host.stdout.take().ok_or("Missing host stdout")?);
        let mut line = String::new();
        output.read_line(&mut line)?;
        let invite = line
            .trim()
            .strip_prefix("HAY_INVITE ")
            .ok_or("Host did not generate an invitation")?;
        let guest = Command::new(&exe)
            .args(["--collab", "join"])
            .arg(&guest_path)
            .arg(invite)
            .output()?;
        if !guest.status.success() {
            return Err(format!(
                "Guest failed: {}",
                String::from_utf8_lossy(&guest.stderr).trim()
            )
            .into());
        }
        let mut log = String::new();
        output.read_to_string(&mut log)?;
        if !host.wait()?.success() {
            return Err("Host instance failed".into());
        }
        Ok((log, String::from_utf8(guest.stdout)?))
    })();
    if exchanged.is_err() {
        let _ = host.kill();
        let _ = host.wait();
    }
    let (host_log, guest_log) = exchanged?;

    let prefix = format!("HAY_SYNC {route:?} ");
    let host_peer = host_log.lines().find_map(|line| line.strip_prefix(&prefix));
    let guest_peer = guest_log
        .lines()
        .find_map(|line| line.strip_prefix(&prefix));
    if host_peer.is_none() || guest_peer.is_none() || host_peer == guest_peer {
        return Err(format!(
            "Both instances did not confirm the {route:?} route with distinct identities"
        )
        .into());
    }

    for path in [&host_path, &guest_path] {
        let document = ProjectDoc::load(path)?;
        if document.drum_session()?.as_ref() != Some(&drums)
            || document.track_mix(track.id)?.level != 53
        {
            return Err(format!("Missing collaboration changes in {}", path.display()).into());
        }
    }
    println!(
        "{route:?}: two processes of the same binary recovered the host's hi-hat and the guest's fader at 53."
    );
    Ok(())
}

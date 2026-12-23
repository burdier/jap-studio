use super::{AudioFile, Progress, Source, drums, separate};
use crate::ui::clip_actions::write_new_wav_f32;
use std::{
    borrow::Cow,
    fs,
    path::{Path, PathBuf},
    sync::{Arc, atomic::Ordering::Relaxed},
    time::{SystemTime, UNIX_EPOCH},
};

pub(super) struct Batch {
    pub files: Vec<Arc<AudioFile>>,
    pub map: Option<Result<drums::DrumMap, String>>,
    folder: Option<PathBuf>,
}
impl Batch {
    pub fn keep(&mut self) {
        self.folder = None
    }
}
impl Drop for Batch {
    fn drop(&mut self) {
        // Never remove anything from the export directory except this job's files.
        if let Some(dir) = self.folder.take() {
            for file in [
                "drums.wav",
                "bass.wav",
                "other.wav",
                "vocals.wav",
                "drm-pads.wav",
            ] {
                let _ = fs::remove_file(dir.join(file));
            }
            let _ = fs::remove_dir(dir);
        }
    }
}

#[cfg(unix)]
fn available(dir: &Path) -> Option<u64> {
    use std::os::unix::ffi::OsStrExt;
    let path = std::ffi::CString::new(dir.as_os_str().as_bytes()).ok()?;
    let mut info = std::mem::MaybeUninit::<libc::statvfs>::uninit();
    // SAFETY: path is NUL terminated. statvfs initializes info on success only.
    let info = unsafe {
        if libc::statvfs(path.as_ptr(), info.as_mut_ptr()) != 0 {
            return None;
        }
        info.assume_init()
    };
    Some((info.f_bavail as u64).saturating_mul(info.f_frsize as u64))
}
#[cfg(not(unix))]
fn available(_: &Path) -> Option<u64> {
    None
}

fn source_frames(src: &Source) -> Cow<'_, [[f32; 2]]> {
    let tail = &src.clip.file.frames[src.first..];
    if src.len <= tail.len() {
        Cow::Borrowed(&tail[..src.len])
    } else {
        Cow::Owned(tail.iter().copied().cycle().take(src.len).collect())
    }
}
// History and reopened projects resolve relative media paths from the .loro.
// Never leave generated assets relative to the desktop launcher's process cwd.
fn output_base(root: PathBuf, project: Option<&Path>) -> Result<PathBuf, String> {
    let root = if let Ok(rest) = root.strip_prefix("~") {
        dirs::home_dir()
            .ok_or("Home directory not found")?
            .join(rest)
    } else if root.is_absolute() {
        root
    } else {
        let parent = project
            .and_then(Path::parent)
            .map(Path::to_path_buf)
            .or_else(|| {
                dirs::audio_dir()
                    .or_else(dirs::home_dir)
                    .map(|p| p.join("Jap Studio"))
            })
            .ok_or("Set an export folder first")?;
        parent.join(root)
    };
    let base = root.join("Stems");
    fs::create_dir_all(&base).map_err(|e| format!("{} · {e}", base.display()))?;
    base.canonicalize()
        .map_err(|e| format!("{} · {e}", base.display()))
}

pub(super) fn run(
    src: &Source,
    root: PathBuf,
    project: Option<&Path>,
    state: &Progress,
) -> Result<Batch, String> {
    let base = output_base(root, project)?;
    let rate = src.clip.file.sample_rate;
    let needed = src.len as u64 * 32 + u64::from(rate) * 32 * 8 + 64 * 1024 * 1024;
    if available(&base).is_some_and(|free| free < needed) {
        return Err(format!(
            "Free at least {} MB in {} or select a shorter passage.",
            needed.div_ceil(1_000_000),
            base.display()
        ));
    }
    let data = source_frames(src);
    let output = separate::separate(&data, rate, |f| {
        state.percent.store((f.clamp(0., 1.) * 90.) as u8, Relaxed);
        !state.cancelled.load(Relaxed)
    })?;
    drop(data);
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_nanos();
    let dir = base.join(format!("Jap-{stamp}"));
    fs::create_dir(&dir).map_err(|e| format!("{} · {e}", dir.display()))?;
    let mut batch = Batch {
        files: Vec::with_capacity(4),
        map: None,
        folder: Some(dir.clone()),
    };
    for (i, (name, pcm)) in ["drums", "bass", "other", "vocals"]
        .into_iter()
        .zip(output)
        .enumerate()
    {
        if state.cancelled.load(Relaxed) {
            return Err(separate::CANCELLED.into());
        }
        if pcm.len() != src.len || pcm.iter().flatten().any(|x| !x.is_finite()) {
            return Err(format!("Invalid {name} stem"));
        }
        let path = dir.join(format!("{name}.wav"));
        write_new_wav_f32(&path, rate, &pcm)?;
        batch.files.push(Arc::new(AudioFile::from_frames(
            format!("{name}.wav"),
            Some(path),
            rate,
            pcm,
        )));
        state.percent.store(91 + i as u8 * 2, Relaxed);
    }
    if state.cancelled.load(Relaxed) {
        return Err(separate::CANCELLED.into());
    }
    batch.map = Some(drums::prepare(&batch.files[0], src.bpm));
    Ok(batch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::AudioClip;
    use elevate::musical::{
        clip::{ClipId, ClipProps},
        track::TrackId,
    };

    fn input() -> Source {
        Source {
            clip: AudioClip {
                id: ClipId::fresh(),
                name: "Test".into(),
                file: Arc::new(AudioFile::from_frames(
                    "hit".into(),
                    None,
                    8000,
                    (0..16_000).map(|n| [n as f32, -(n as f32)]).collect(),
                )),
                processing: Default::default(),
                source_path_override: None,
                track: 0,
                start_beat: 4.,
                trim_start: 0.25,
                trim_len: Some(2.),
                props: ClipProps {
                    looped: true,
                    ..Default::default()
                },
            },
            owner: TrackId(9),
            bpm: 120.,
            first: 2_000,
            len: 16_000,
            offset: 0,
            whole: true,
        }
    }
    #[test]
    fn trimmed_loop_wraps_at_the_first_audible_frame_and_region_keeps_its_offset() {
        let mut src = input();
        let pcm = source_frames(&src);
        assert_eq!(pcm.len(), 16_000);
        assert_eq!(pcm[13_999][0], 15_999.);
        assert_eq!(pcm[14_000][1], -2_000.);
        drop(pcm);
        src.first = 6_000;
        src.len = 800;
        src.offset = 4_000;
        src.whole = false;
        assert_eq!(src.beat(), 5.);
        assert_eq!(source_frames(&src)[799], [6799., -6799.]);
    }
    #[test]
    fn commit_follows_stable_identity_and_rejects_stale_audio_or_tempo() {
        let s = input();
        let mut c = s.clip.clone();
        c.track = 2;
        assert!(s.matches(&c, s.owner, 120.));
        assert!(!s.matches(&c, TrackId(10), 120.));
        assert!(!s.matches(&c, s.owner, 119.));
        c.file = input().clip.file;
        assert!(!s.matches(&c, s.owner, 120.));
        c.file = s.clip.file.clone();
        c.props.muted = true;
        assert!(!s.matches(&c, s.owner, 120.));
    }
    #[test]
    fn relative_exports_follow_the_project_and_reopen_from_another_working_directory() {
        let path = std::env::temp_dir().join(format!("jap-export-test-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        let project = path.join("session.loro");
        let base = output_base("exports".into(), Some(&project)).unwrap();
        assert!(base.is_absolute());
        assert_eq!(base, path.canonicalize().unwrap().join("exports/Stems"));
        assert_eq!(output_base(path.join("exports"), None).unwrap(), base);
        fs::remove_dir(base).unwrap();
        fs::remove_dir(path.join("exports")).unwrap();
        fs::remove_dir(path).unwrap();
    }
    #[test]
    fn cancelling_keeps_preexisting_audio_outside_the_new_output_folder() {
        let path = std::env::temp_dir().join(format!("jap-stem-test-{}", std::process::id()));
        fs::create_dir(&path).unwrap();
        let recovery = path.join("other-project.wav");
        fs::write(&recovery, b"existing").unwrap();
        fs::write(path.join("drums.wav"), b"new").unwrap();
        drop(Batch {
            folder: Some(path.clone()),
            files: vec![],
            map: None,
        });
        assert!(!path.join("drums.wav").exists());
        assert_eq!(fs::read(&recovery).unwrap(), b"existing");
        fs::remove_file(recovery).unwrap();
        fs::remove_dir(path).unwrap();
    }
}

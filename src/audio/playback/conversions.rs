//! Keep only the rate conversion, never a mix, playhead, envelope or plugin state.
//! The cache belongs to one editor. All conversion and locking happen on preparation workers.
use crate::audio::{
    AudioFile, device::AudioConfig, export::resample, output::choose_output_config,
};
use elevate::StereoFrame;
use std::{
    collections::HashMap,
    sync::{Arc, Mutex, OnceLock, Weak},
};

type Frames = Arc<Vec<StereoFrame>>;
type Slot = Arc<OnceLock<Result<Frames, String>>>;
const LIMIT: usize = 192 * 1024 * 1024;

struct Entry {
    source: Weak<AudioFile>,
    bytes: usize,
    slot: Slot,
}
#[derive(Default)]
struct Store {
    entries: HashMap<(usize, u32), Entry>,
    bytes: usize,
}
#[derive(Clone, Default)]
pub(crate) struct PlaybackCache(Arc<Mutex<Store>>);

impl PlaybackCache {
    /// No file path lookup. Replacing a file or editing samples creates a different Arc.
    /// Keeping a Weak alive prevents the allocator from reusing an entry's address.
    fn slot(&self, file: &Arc<AudioFile>, rate: u32) -> Option<Slot> {
        if file.sample_rate == 0 || file.sample_rate == rate || rate == 0 {
            return None;
        }
        let key = (Arc::as_ptr(file) as usize, rate);
        let mut store = self.0.lock().ok()?;
        if let Some(entry) = store.entries.get(&key) {
            return Some(entry.slot.clone());
        }
        let frames = (file.frames.len() as u128 * rate as u128).div_ceil(file.sample_rate as u128);
        let bytes = usize::try_from(frames)
            .ok()?
            .checked_add(32)?
            .checked_mul(size_of::<StereoFrame>())?;
        if bytes > LIMIT - store.bytes {
            return None;
        }
        let slot = Slot::default();
        store.bytes += bytes;
        store.entries.insert(
            key,
            Entry {
                source: Arc::downgrade(file),
                bytes,
                slot: slot.clone(),
            },
        );
        Some(slot)
    }

    fn convert(file: &AudioFile, rate: u32) -> Result<Frames, String> {
        resample(&file.frames, file.sample_rate, rate).map(Arc::new)
    }

    pub(super) fn get(&self, file: &Arc<AudioFile>, rate: u32) -> Result<Frames, String> {
        match self.slot(file, rate) {
            Some(slot) => slot.get_or_init(|| Self::convert(file, rate)).clone(),
            None => Self::convert(file, rate),
        }
    }

    fn prune(&self, rate: u32) {
        if let Ok(mut store) = self.0.lock() {
            store.entries.retain(|&(_, hz), entry| {
                hz == rate
                    && entry.source.strong_count() > 0
                    && !entry.slot.get().is_some_and(Result::is_err)
            });
            store.bytes = store.entries.values().map(|entry| entry.bytes).sum();
        }
    }

    /// A missed prediction (e.g. another default device) always falls back to the actual rate.
    pub(crate) fn warm(&self, files: Vec<Weak<AudioFile>>, audio: AudioConfig) {
        if files.is_empty() {
            return;
        }
        let cache = self.clone();
        let _ = std::thread::Builder::new()
            .name("jap-rate-prepare".into())
            .spawn(move || {
                let Some(rate) = audio.sample_rate.or_else(|| {
                    let device = audio.device(false).ok()?;
                    Some(
                        choose_output_config(&device, &audio)
                            .ok()?
                            .config
                            .sample_rate,
                    )
                }) else {
                    return;
                };
                cache.prune(rate);
                for weak in files {
                    if Arc::strong_count(&cache.0) == 1 {
                        break;
                    }
                    if let Some(file) = weak.upgrade()
                        && let Some(slot) = cache.slot(&file, rate)
                    {
                        let _ = slot.get_or_init(|| Self::convert(&file, rate));
                    }
                }
            });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn source(x: f32) -> Arc<AudioFile> {
        Arc::new(AudioFile::from_frames(
            "same.wav".into(),
            None,
            44100,
            vec![[x, -x]; 4410],
        ))
    }

    #[test]
    fn playback_cache_reuses_identical_pcm_and_separates_sources_and_rates() {
        let cache = PlaybackCache::default();
        let a = source(0.4);
        let b = source(0.2);
        let frames = cache.get(&a, 48000).unwrap();
        assert_eq!(*frames, resample(&a.frames, 44100, 48000).unwrap());
        assert!(Arc::ptr_eq(&frames, &cache.get(&a, 48000).unwrap()));
        assert_ne!(*frames, *cache.get(&b, 48000).unwrap());
        assert_ne!(frames.len(), cache.get(&a, 32000).unwrap().len());
        assert!(cache.slot(&a, 44100).is_none());
        drop(b);
        cache.prune(48000);
        assert_eq!(cache.0.lock().unwrap().entries.len(), 1);
        drop(a);
        cache.prune(48000);
        assert_eq!(cache.0.lock().unwrap().bytes, 0);
    }

    #[test]
    fn playback_cache_racing_play_shares_conversion_and_full_cache_falls_back() {
        let cache = PlaybackCache::default();
        let file = source(0.5);
        let (a, b) = std::thread::scope(|s| {
            let first = s.spawn(|| cache.get(&file, 48000).unwrap());
            let second = cache.get(&file, 48000).unwrap();
            (first.join().unwrap(), second)
        });
        assert!(Arc::ptr_eq(&a, &b));
        cache.0.lock().unwrap().bytes = LIMIT;
        let other = source(0.1);
        assert!(cache.slot(&other, 48000).is_none());
        assert_eq!(
            *cache.get(&other, 48000).unwrap(),
            resample(&other.frames, 44100, 48000).unwrap()
        );
    }
}

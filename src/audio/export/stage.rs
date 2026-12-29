//! Bounded two-pass normalization storage, checked again before publication.
use sha2::{Digest, Sha256};
use std::{
    fs::{self, File, OpenOptions},
    io::{BufReader, BufWriter, Read, Seek, SeekFrom, Write},
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};
/// Temporary raw `f32` staging file for 2-pass export (LUFS normalization) with bounded RAM.
pub(super) struct StageFile {
    path: PathBuf,
    identity: fs::Metadata,
    writer: Option<BufWriter<File>>,
    total_samples: u64,
    checksum: Sha256,
}

impl StageFile {
    pub fn create() -> Result<Self, String> {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        let path = std::env::temp_dir().join(format!(
            ".hay-export-stage-{}-{}.f32",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        let mut options = OpenOptions::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let file = options
            .write(true)
            .read(true)
            .create_new(true)
            .open(&path)
            .map_err(|e| format!("Normalization staging file: {e}"))?;
        Ok(Self {
            path,
            identity: file.metadata().map_err(|e| e.to_string())?,
            writer: Some(BufWriter::with_capacity(64 * 1024, file)),
            total_samples: 0,
            checksum: Sha256::new(),
        })
    }

    pub fn write(&mut self, samples: &[f32]) -> Result<(), String> {
        let writer = self.writer.as_mut().ok_or("StageFile closed")?;
        let mut bytes = [0u8; 4096];
        let mut offset = 0;
        while offset < samples.len() {
            let count = (samples.len() - offset).min(bytes.len() / 4);
            for (i, &sample) in samples[offset..offset + count].iter().enumerate() {
                bytes[i * 4..i * 4 + 4].copy_from_slice(&sample.to_ne_bytes());
            }
            writer
                .write_all(&bytes[..count * 4])
                .map_err(|e| format!("Error writing staging file: {e}"))?;
            self.checksum.update(&bytes[..count * 4]);
            offset += count;
        }
        self.total_samples += samples.len() as u64;
        Ok(())
    }

    pub fn total_samples(&self) -> u64 {
        self.total_samples
    }

    pub fn rewind_reader(&mut self) -> Result<StageReader, String> {
        let mut writer = self.writer.take().ok_or("StageFile already consumed")?;
        writer
            .flush()
            .map_err(|e| format!("Error flushing staging file: {e}"))?;
        let mut file = writer
            .into_inner()
            .map_err(|e| format!("Error releasing staging file: {e}"))?;
        if file.metadata().map_err(|e| e.to_string())?.len()
            != self.total_samples.checked_mul(4).ok_or("Stage too long")?
        {
            return Err("Normalization stage length changed".into());
        }
        file.seek(SeekFrom::Start(0))
            .map_err(|e| format!("Error rewinding staging file: {e}"))?;
        Ok(StageReader {
            inner: BufReader::with_capacity(64 * 1024, file),
            digest: Sha256::new(),
            expected: self.checksum.clone().finalize().into(),
        })
    }
}

impl Drop for StageFile {
    fn drop(&mut self) {
        self.writer = None;
        crate::audio::file_identity::remove_owned(&self.path, &self.identity);
    }
}

pub(super) struct StageReader {
    inner: BufReader<File>,
    digest: Sha256,
    expected: [u8; 32],
}

/// Reads blocks of `f32` from `reader` into `out` (returns the number of samples read).
pub(super) fn read_f32_chunk(
    reader: &mut StageReader,
    byte_buf: &mut [u8],
    out: &mut Vec<f32>,
) -> Result<usize, String> {
    out.clear();
    let max_bytes = byte_buf.len() - (byte_buf.len() % 8);
    if max_bytes == 0 {
        return Err("Stage buffer too small".into());
    }
    let mut filled = 0;
    while filled < max_bytes {
        match reader.inner.read(&mut byte_buf[filled..max_bytes]) {
            Ok(0) => break,
            Ok(n) => filled += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(format!("Error reading staging file: {e}")),
        }
    }
    if filled % 4 != 0 {
        return Err("Partial sample in normalization stage".into());
    }
    reader.digest.update(&byte_buf[..filled]);
    if filled == 0 && <[u8; 32]>::from(reader.digest.clone().finalize()) != reader.expected {
        return Err("Audio changed between normalization passes".into());
    }
    let valid_bytes = filled;
    for chunk in byte_buf[..valid_bytes].chunks_exact(4) {
        let sample = f32::from_ne_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        if !crate::audio::safety::valid_bus_sample(sample) {
            return Err("Damaged normalization sample".into());
        }
        out.push(sample);
    }
    Ok(out.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn changed_length_or_content_never_passes_two_pass_verification() {
        for size in [7, 8, 9] {
            let mut stage = StageFile::create().unwrap();
            stage.write(&[0.3, -0.6]).unwrap();
            let writer = stage.writer.as_mut().unwrap();
            writer.flush().unwrap();
            let f = writer.get_mut();
            f.set_len(size).unwrap();
            f.rewind().unwrap();
            f.write_all(&0.75f32.to_ne_bytes()).unwrap();
            if size != 8 {
                assert!(stage.rewind_reader().is_err());
                continue;
            }
            let mut reader = stage.rewind_reader().unwrap();
            let mut out = vec![];
            assert_eq!(
                read_f32_chunk(&mut reader, &mut [0; 16], &mut out).unwrap(),
                2
            );
            assert!(read_f32_chunk(&mut reader, &mut [0; 16], &mut out).is_err());
        }
    }

    #[test]
    fn rejects_partial_or_damaged_pcm_even_after_rewind() {
        for bytes in [
            vec![1, 2, 3],
            f32::NAN.to_ne_bytes().to_vec(),
            100f32.to_ne_bytes().to_vec(),
        ] {
            let mut stage = StageFile::create().unwrap();
            stage.write(&[0.2]).unwrap();
            let mut reader = stage.rewind_reader().unwrap();
            std::fs::write(&stage.path, &bytes).unwrap();
            assert!(read_f32_chunk(&mut reader, &mut [0; 8], &mut vec![]).is_err());
        }
    }
}

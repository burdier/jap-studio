//! Disk writer. Fill known queue overruns on the input clock, never on the RT thread.
use super::{CapturedFrame, RecorderShared};
use rtrb::Consumer;
use std::{
    fs::File,
    io::{BufWriter, Seek, SeekFrom, Write},
    path::Path,
    sync::atomic::Ordering,
    thread,
    time::Duration,
};

fn fill_gap(writer: &mut impl Write, mut frames: u64) -> Result<(), String> {
    const ZERO: [u8; 8192] = [0; 8192];
    while frames > 0 {
        let n = frames.min(1024);
        writer
            .write_all(&ZERO[..n as usize * 8])
            .map_err(|e| format!("Error preserving recording position: {e}"))?;
        frames -= n;
    }
    Ok(())
}

fn wav_header_f32_stereo(sample_rate: u32, data_bytes: u32) -> [u8; 44] {
    let channels: u16 = 2;
    let bits_per_sample: u16 = 32;
    let block_align = channels * (bits_per_sample / 8);
    let byte_rate = sample_rate.saturating_mul(u32::from(block_align));
    let riff_size = 36u32.saturating_add(data_bytes);
    let mut header = [0u8; 44];
    header[0..4].copy_from_slice(b"RIFF");
    header[4..8].copy_from_slice(&riff_size.to_le_bytes());
    header[8..12].copy_from_slice(b"WAVE");
    header[12..16].copy_from_slice(b"fmt ");
    header[16..20].copy_from_slice(&16u32.to_le_bytes());
    header[20..22].copy_from_slice(&3u16.to_le_bytes()); // IEEE float
    header[22..24].copy_from_slice(&channels.to_le_bytes());
    header[24..28].copy_from_slice(&sample_rate.to_le_bytes());
    header[28..32].copy_from_slice(&byte_rate.to_le_bytes());
    header[32..34].copy_from_slice(&block_align.to_le_bytes());
    header[34..36].copy_from_slice(&bits_per_sample.to_le_bytes());
    header[36..40].copy_from_slice(b"data");
    header[40..44].copy_from_slice(&data_bytes.to_le_bytes());
    header
}

pub(super) fn run_wav_writer(
    path: &Path,
    sample_rate: u32,
    mut consumer: Consumer<CapturedFrame>,
    shared: &RecorderShared,
) -> Result<u64, String> {
    let file = File::create(path)
        .map_err(|e| format!("Could not create recording file {}: {e}", path.display()))?;
    let mut writer = BufWriter::with_capacity(65_536, file);
    writer
        .write_all(&wav_header_f32_stereo(sample_rate, 0))
        .map_err(|e| format!("Error writing WAV header: {e}"))?;

    let mut total_frames: u64 = 0;
    let mut bytes_buf = Vec::with_capacity(4096 * 8);
    loop {
        let mut drained = 0usize;
        bytes_buf.clear();
        while drained < 4096 {
            let Ok((at, [l, r])) = consumer.pop() else {
                break;
            };
            let next = total_frames + drained as u64;
            if at > next {
                writer
                    .write_all(&bytes_buf)
                    .map_err(|e| format!("Error writing recorded audio: {e}"))?;
                bytes_buf.clear();
                fill_gap(&mut writer, at - next)?;
                total_frames += at - next;
            }
            bytes_buf.extend_from_slice(&l.to_le_bytes());
            bytes_buf.extend_from_slice(&r.to_le_bytes());
            drained += 1;
        }
        if drained > 0 {
            writer
                .write_all(&bytes_buf)
                .map_err(|e| format!("Error writing recorded audio: {e}"))?;
            total_frames += drained as u64;
            continue;
        }
        // The last callback can have published frames between the empty pop
        // and Stop. Recheck after acquiring Stop, once the input has shut down.
        if shared.stop_writer.load(Ordering::Acquire) {
            if consumer.is_empty() {
                let end = shared.elapsed_frames.load(Ordering::Acquire);
                if end > total_frames {
                    fill_gap(&mut writer, end - total_frames)?;
                    total_frames = end;
                }
                break;
            }
            continue;
        }
        thread::sleep(Duration::from_millis(8));
    }

    writer
        .flush()
        .map_err(|e| format!("Error flushing recording buffer: {e}"))?;
    let mut file = writer
        .into_inner()
        .map_err(|e| format!("Error finalizing WAV file: {e}"))?;
    let data_bytes = u32::try_from(total_frames.saturating_mul(8))
        .map_err(|_| "Recording exceeded the 4 GB WAV format limit".to_string())?;
    file.seek(SeekFrom::Start(0))
        .map_err(|e| format!("Error updating WAV header: {e}"))?;
    file.write_all(&wav_header_f32_stereo(sample_rate, data_bytes))
        .map_err(|e| format!("Error writing final WAV header: {e}"))?;
    file.flush()
        .map_err(|e| format!("Error syncing WAV file: {e}"))?;
    Ok(total_frames)
}

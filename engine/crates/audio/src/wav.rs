//! 16-bit stereo WAV at the engine's sample rate.
use crate::SAMPLE_RATE;

/// Interleaved left/right samples.
pub fn pcm(frames: &[[f32; 2]]) -> Vec<i16> {
    frames.iter().flatten().map(|s| (s.clamp(-1.0, 1.0) * 32767.0) as i16).collect()
}

fn header(data: u32) -> Vec<u8> {
    let mut w = Vec::with_capacity(44);
    w.extend(b"RIFF");
    w.extend((36 + data).to_le_bytes());
    w.extend(b"WAVEfmt ");
    w.extend(16u32.to_le_bytes());
    w.extend(1u16.to_le_bytes());
    w.extend(2u16.to_le_bytes());
    w.extend(SAMPLE_RATE.to_le_bytes());
    w.extend((SAMPLE_RATE * 4).to_le_bytes());
    w.extend(4u16.to_le_bytes());
    w.extend(16u16.to_le_bytes());
    w.extend(b"data");
    w.extend(data.to_le_bytes());
    w
}

pub fn encode(samples: &[i16]) -> Vec<u8> {
    let mut w = header(samples.len() as u32 * 2);
    w.extend(samples.iter().flat_map(|s| s.to_le_bytes()));
    w
}

/// Reads back a file written by `encode` (44-byte header only).
pub fn decode(file: &[u8]) -> Result<Vec<i16>, String> {
    if file.len() < 44 || file[..44] != header(file.len() as u32 - 44)[..] {
        return Err("expected a 48 kHz 16-bit stereo WAV".into());
    }
    Ok(file[44..].chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]])).collect())
}

#[cfg(test)]
mod tests {
    #[test]
    fn round_trip() {
        let samples = vec![1, -2, 300, -32767];
        assert_eq!(super::decode(&super::encode(&samples)).unwrap(), samples);
        assert!(super::decode(b"nope").is_err());
    }
}

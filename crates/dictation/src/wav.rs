//! src/shared/wav.ts: 16 kHz mono PCM16 WAV for the server engine, reading WAV files (tests, examples),
//! downsampling and the level meter.

/// Linear-interpolating resampler (good enough for speech going into an ASR model that wants 16 kHz).
pub fn resample(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || input.is_empty() {
        return input.to_vec();
    }
    let ratio = from as f64 / to as f64;
    let n = ((input.len() as f64) / ratio).floor() as usize;
    let mut out = Vec::with_capacity(n);
    if ratio > 1. {
        // downsampling: average the source samples each output sample covers (cheap low-pass)
        for i in 0..n {
            let a = (i as f64 * ratio) as usize;
            let b = (((i + 1) as f64 * ratio) as usize).min(input.len()).max(a + 1);
            let s: f32 = input[a..b].iter().sum();
            out.push(s / (b - a) as f32);
        }
    } else {
        for i in 0..n {
            let x = i as f64 * ratio;
            let a = x.floor() as usize;
            let f = (x - a as f64) as f32;
            let s0 = input[a.min(input.len() - 1)];
            let s1 = input[(a + 1).min(input.len() - 1)];
            out.push(s0 + (s1 - s0) * f);
        }
    }
    out
}

/// PCM16 mono WAV bytes.
pub fn encode_wav(samples: &[f32], rate: u32) -> Vec<u8> {
    let data_len = (samples.len() * 2) as u32;
    let mut v = Vec::with_capacity(44 + data_len as usize);
    v.extend_from_slice(b"RIFF");
    v.extend_from_slice(&(36 + data_len).to_le_bytes());
    v.extend_from_slice(b"WAVEfmt ");
    v.extend_from_slice(&16u32.to_le_bytes());
    v.extend_from_slice(&1u16.to_le_bytes()); // PCM
    v.extend_from_slice(&1u16.to_le_bytes()); // mono
    v.extend_from_slice(&rate.to_le_bytes());
    v.extend_from_slice(&(rate * 2).to_le_bytes());
    v.extend_from_slice(&2u16.to_le_bytes());
    v.extend_from_slice(&16u16.to_le_bytes());
    v.extend_from_slice(b"data");
    v.extend_from_slice(&data_len.to_le_bytes());
    for s in samples {
        v.extend_from_slice(&((s.clamp(-1., 1.) * 32767.) as i16).to_le_bytes());
    }
    v
}

/// Reads a PCM WAV (8/16/24/32-bit int or 32-bit float, any channels and rate) into mono f32 at 16 kHz.
pub fn decode_wav(bytes: &[u8]) -> anyhow::Result<Vec<f32>> {
    anyhow::ensure!(bytes.len() > 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WAVE", "keine WAV-Datei");
    let (mut fmt, mut channels, mut rate, mut bits, mut data) = (0u16, 1u16, 16_000u32, 16u16, None);
    let mut i = 12;
    while i + 8 <= bytes.len() {
        let id = &bytes[i..i + 4];
        let len = u32::from_le_bytes(bytes[i + 4..i + 8].try_into()?) as usize;
        let body = &bytes[i + 8..(i + 8 + len).min(bytes.len())];
        if id == b"fmt " && body.len() >= 16 {
            fmt = u16::from_le_bytes([body[0], body[1]]);
            channels = u16::from_le_bytes([body[2], body[3]]).max(1);
            rate = u32::from_le_bytes(body[4..8].try_into()?);
            bits = u16::from_le_bytes([body[14], body[15]]);
            if fmt == 0xFFFE && body.len() >= 26 {
                fmt = u16::from_le_bytes([body[24], body[25]]); // WAVE_FORMAT_EXTENSIBLE sub-format
            }
        } else if id == b"data" {
            data = Some(body);
        }
        i += 8 + len + (len & 1);
    }
    let data = data.ok_or_else(|| anyhow::anyhow!("WAV ohne Daten"))?;
    let bps = (bits / 8) as usize;
    anyhow::ensure!(bps > 0, "ungültige WAV-Bittiefe");
    let frame = bps * channels as usize;
    let mut mono = Vec::with_capacity(data.len() / frame);
    for f in data.chunks_exact(frame) {
        let mut sum = 0.;
        for c in f.chunks_exact(bps) {
            sum += match (fmt, bits) {
                (3, 32) => f32::from_le_bytes(c.try_into()?),
                (_, 8) => (c[0] as f32 - 128.) / 128.,
                (_, 16) => i16::from_le_bytes([c[0], c[1]]) as f32 / 32768.,
                (_, 24) => (i32::from_le_bytes([0, c[0], c[1], c[2]]) >> 8) as f32 / 8_388_608.,
                (_, 32) => i32::from_le_bytes(c.try_into()?) as f32 / 2_147_483_648.,
                _ => anyhow::bail!("WAV-Format nicht unterstützt"),
            };
        }
        mono.push(sum / channels as f32);
    }
    Ok(resample(&mono, rate, crate::SAMPLE_RATE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_round_trip_and_resample() {
        let tone: Vec<f32> = (0..16_000).map(|i| (i as f32 * 0.05).sin() * 0.5).collect();
        let back = decode_wav(&encode_wav(&tone, 16_000)).unwrap();
        assert_eq!(back.len(), tone.len());
        assert!((back[100] - tone[100]).abs() < 1e-3);
        assert_eq!(resample(&vec![0.; 48_000], 48_000, 16_000).len(), 16_000);
        assert_eq!(resample(&vec![0.; 8_000], 8_000, 16_000).len(), 16_000);
    }
}

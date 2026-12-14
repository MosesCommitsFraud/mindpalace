//! Microphone capture with cpal (dictation.ts startDictation / stopDictation). The stream lives on its own
//! thread (a cpal stream is not `Send` on every platform); samples are collected mono at the device rate and
//! resampled to 16 kHz when the recording stops. The live loudness (dBFS, ~30 ms window) feeds the Dot scope.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

/// levelOf (shared/wav.ts): RMS in dB mapped -60..0 dB → 0..1.
pub fn level_of(samples: &[f32]) -> f32 {
    ((loudness_of(samples) + 60.) / 60.).clamp(0., 1.)
}

/// RMS loudness in dBFS (-120 for silence).
pub fn loudness_of(samples: &[f32]) -> f32 {
    if samples.is_empty() {
        return -120.;
    }
    let rms = (samples.iter().map(|s| s * s).sum::<f32>() / samples.len() as f32).sqrt();
    if rms <= 0. { -120. } else { (20. * rms.log10()).max(-120.) }
}

/// Names of the input devices ("" = system default is handled by the caller).
pub fn input_devices() -> Vec<String> {
    let host = cpal::default_host();
    host.input_devices().map(|ds| ds.filter_map(|d| d.description().ok().map(|x| x.name().to_string())).collect()).unwrap_or_default()
}

/// Name of the system's default input device.
pub fn default_input_name() -> Option<String> {
    cpal::default_host().default_input_device().and_then(|d| d.description().ok().map(|x| x.name().to_string()))
}

/// Windows takes seconds for the first device enumeration of a process (Electron measured 5–30 s); afterwards it
/// is fast. Do it once in the background at startup (dictation.ts warmUpDictation). Idempotent.
pub fn warm_up() {
    static WARM: OnceLock<()> = OnceLock::new();
    WARM.get_or_init(|| {
        std::thread::Builder::new()
            .name("dictation-warmup".into())
            .spawn(|| {
                let host = cpal::default_host();
                if let Some(d) = host.default_input_device() {
                    let _ = d.default_input_config();
                }
            })
            .ok();
    });
}

struct Shared {
    samples: Mutex<Vec<f32>>,
    /// f32 bits of the latest loudness in dBFS
    loudness: AtomicU32,
    stop: AtomicBool,
}

/// A running recording. Drop or `stop` it to close the microphone.
pub struct Recorder {
    shared: Arc<Shared>,
    rate: u32,
    started: Instant,
    thread: Option<std::thread::JoinHandle<()>>,
}

fn mic_error(e: &cpal::Error) -> String {
    let s = e.to_string();
    let l = s.to_lowercase();
    if l.contains("denied") || l.contains("access") {
        tr!("Kein Zugriff aufs Mikrofon. Windows-Einstellungen › Datenschutz › Mikrofon: Desktop-Apps den Zugriff erlauben.", "No access to the microphone. Windows Settings › Privacy › Microphone: let desktop apps access it.").into()
    } else if l.contains("busy") || l.contains("in use") {
        tr!("Das Mikrofon wird gerade von einer anderen App blockiert.", "Another app is using the microphone right now.").into()
    } else {
        trf!("Aufnahme fehlgeschlagen: {s}", "Recording failed: {s}")
    }
}

impl Recorder {
    /// Opens the microphone (`device` = name, or None/"" for the system default) and starts recording.
    /// Blocks until the stream runs or fails (typically a few ms; the first time per process can be slow).
    pub fn start(device: Option<&str>) -> Result<Recorder, String> {
        let shared = Arc::new(Shared { samples: Mutex::new(Vec::with_capacity(48_000 * 30)), loudness: AtomicU32::new((-120f32).to_bits()), stop: AtomicBool::new(false) });
        let (tx, rx) = mpsc::channel::<Result<u32, String>>();
        let sh = shared.clone();
        let device = device.filter(|d| !d.is_empty()).map(str::to_string);
        let thread = std::thread::Builder::new()
            .name("dictation-mic".into())
            .spawn(move || {
                let host = cpal::default_host();
                let dev = match &device {
                    Some(name) => host
                        .input_devices()
                        .ok()
                        .and_then(|mut ds| ds.find(|d| d.description().ok().is_some_and(|x| x.name() == name)))
                        .or_else(|| host.default_input_device()),
                    None => host.default_input_device(),
                };
                let Some(dev) = dev else {
                    let _ = tx.send(Err(tr!("Kein Mikrofon gefunden.", "No microphone found.").into()));
                    return;
                };
                let config = match dev.default_input_config() {
                    Ok(c) => c,
                    Err(e) => {
                        let _ = tx.send(Err(mic_error(&e)));
                        return;
                    }
                };
                let channels = config.channels().max(1) as usize;
                let rate = config.sample_rate();
                let fmt = config.sample_format();
                let stream_config: cpal::StreamConfig = config.into();
                // recent samples for the loudness window
                let window = (rate as usize / 33).max(256);
                let err_fn = |e: cpal::Error| eprintln!("[dictation] stream error: {e}");
                macro_rules! build {
                    ($t:ty, $conv:expr) => {{
                        let sh = sh.clone();
                        let mut recent: Vec<f32> = Vec::with_capacity(window);
                        dev.build_input_stream::<$t, _, _>(
                            stream_config.clone(),
                            move |data: &[$t], _: &cpal::InputCallbackInfo| {
                                let conv = $conv;
                                let mut buf = sh.samples.lock().unwrap();
                                for frame in data.chunks(channels) {
                                    let s = frame.iter().map(|x| conv(*x)).sum::<f32>() / frame.len() as f32;
                                    buf.push(s);
                                    recent.push(s);
                                }
                                drop(buf);
                                if recent.len() >= window {
                                    sh.loudness.store(loudness_of(&recent).to_bits(), Ordering::Relaxed);
                                    recent.clear();
                                }
                            },
                            err_fn,
                            None,
                        )
                    }};
                }
                let stream = match fmt {
                    cpal::SampleFormat::F32 => build!(f32, |x: f32| x),
                    cpal::SampleFormat::I16 => build!(i16, |x: i16| x as f32 / 32768.),
                    cpal::SampleFormat::I32 => build!(i32, |x: i32| x as f32 / 2_147_483_648.),
                    cpal::SampleFormat::U16 => build!(u16, |x: u16| (x as f32 - 32768.) / 32768.),
                    cpal::SampleFormat::I8 => build!(i8, |x: i8| x as f32 / 128.),
                    cpal::SampleFormat::F64 => build!(f64, |x: f64| x as f32),
                    other => {
                        let _ = tx.send(Err(trf!("Mikrofon-Format {other:?} wird nicht unterstützt.", "Microphone format {other:?} is not supported.")));
                        return;
                    }
                };
                let stream = match stream {
                    Ok(s) => s,
                    Err(e) => {
                        let _ = tx.send(Err(mic_error(&e)));
                        return;
                    }
                };
                if let Err(e) = stream.play() {
                    let _ = tx.send(Err(mic_error(&e)));
                    return;
                }
                let _ = tx.send(Ok(rate));
                while !sh.stop.load(Ordering::Relaxed) {
                    std::thread::sleep(Duration::from_millis(15));
                }
                drop(stream);
            })
            .map_err(|e| e.to_string())?;
        let rate = rx.recv_timeout(Duration::from_secs(40)).map_err(|_| tr!("Das Mikrofon war noch nicht bereit. Bitte gleich nochmal versuchen.", "The microphone was not ready yet. Please try again in a moment.").to_string())??;
        Ok(Recorder { shared, rate, started: Instant::now(), thread: Some(thread) })
    }

    /// Latest loudness in dBFS (about every 30 ms).
    pub fn loudness(&self) -> f32 {
        f32::from_bits(self.shared.loudness.load(Ordering::Relaxed))
    }

    /// 0..1 on the levelOf scale.
    pub fn level(&self) -> f32 {
        ((self.loudness() + 60.) / 60.).clamp(0., 1.)
    }

    pub fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }

    fn close(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }

    /// Closes the microphone and returns the recording as 16 kHz mono samples.
    pub fn stop(mut self) -> Vec<f32> {
        self.close();
        let samples = std::mem::take(&mut *self.shared.samples.lock().unwrap());
        crate::wav::resample(&samples, self.rate, crate::SAMPLE_RATE)
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels() {
        assert_eq!(level_of(&[]), 0.);
        assert_eq!(loudness_of(&[0.; 10]), -120.);
        assert!((loudness_of(&[1.; 10])).abs() < 1e-4);
        assert!((level_of(&[0.1; 100]) - 2. / 3.).abs() < 1e-3); // -20 dB → 40/60
    }
}

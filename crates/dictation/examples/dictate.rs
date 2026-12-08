//! End-to-end check without the window.
//!   cargo run -p mindpalace-dictation --example dictate -- download <model-id>
//!   cargo run -p mindpalace-dictation --example dictate -- wav <model-id> <file.wav> [language]
//!   cargo run -p mindpalace-dictation --example dictate -- mic <model-id> <seconds> [language]
//! MINDPALACE_MODELS_DIR overrides the models folder.

use mindpalace_dictation::{Engine, Recorder, models};
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize| args.get(i).cloned().unwrap_or_default();
    match arg(0).as_str() {
        "download" => {
            let cancel = Arc::new(AtomicBool::new(false));
            let mut last = 0u64;
            let t = Instant::now();
            let res = models::download(&arg(1), &cancel, &mut |p| {
                if p.received / 50_000_000 != last / 50_000_000 || p.state != models::ProgressState::Downloading {
                    println!("{:?} {} / {} {}", p.state, p.received, p.total, p.message.unwrap_or_default());
                }
                last = p.received;
            });
            println!("download: {res:?} in {:.1} s, installed={}", t.elapsed().as_secs_f32(), models::is_installed(models::find(&arg(1)).unwrap()));
        }
        "wav" => {
            let pcm = mindpalace_dictation::wav::decode_wav(&std::fs::read(arg(2)).expect("wav")).expect("decode");
            let mut e = Engine::default();
            let t = Instant::now();
            e.prepare(&arg(1)).expect("load");
            let load = t.elapsed();
            let t = Instant::now();
            let text = e.transcribe(&arg(1), &arg(3), &pcm);
            println!("load {:.1} s, transcribe {:.1} s for {:.1} s audio", load.as_secs_f32(), t.elapsed().as_secs_f32(), pcm.len() as f32 / 16_000.);
            println!("TEXT: {text:?}");
        }
        "mic" => {
            let secs: f32 = arg(2).parse().unwrap_or(3.);
            println!("inputs: {:?}, default: {:?}", mindpalace_dictation::capture::input_devices(), mindpalace_dictation::capture::default_input_name());
            let device = std::env::var("MIC").ok();
            let t = Instant::now();
            let rec = Recorder::start(device.as_deref()).expect("mic");
            println!("mic open in {} ms", t.elapsed().as_millis());
            // PLAY=<wav> PLAY_DEVICE=<output name>: play a file into e.g. a virtual cable while recording
            let _player = std::env::var("PLAY").ok().map(|wav| play(&wav, &std::env::var("PLAY_DEVICE").unwrap_or_default()));
            let until = Instant::now() + std::time::Duration::from_secs_f32(secs);
            while Instant::now() < until {
                std::thread::sleep(std::time::Duration::from_millis(250));
                println!("level {:.2} ({:.0} dBFS)", rec.level(), rec.loudness());
            }
            let pcm = rec.stop();
            println!("{} samples", pcm.len());
            let mut e = Engine::default();
            println!("TEXT: {:?}", e.transcribe(&arg(1), &arg(3), &pcm));
        }
        "play" => {
            let pcm_len = mindpalace_dictation::wav::decode_wav(&std::fs::read(arg(1)).expect("wav")).expect("decode").len();
            let _s = play(&arg(1), &arg(2));
            std::thread::sleep(std::time::Duration::from_secs_f32(pcm_len as f32 / 16_000. + 1.));
        }
        _ => eprintln!("usage: dictate download|wav|mic …"),
    }
}

/// Plays a WAV (resampled to the device rate) on the named output device; keep the stream alive while playing.
fn play(path: &str, device: &str) -> cpal::Stream {
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    let pcm = mindpalace_dictation::wav::decode_wav(&std::fs::read(path).expect("wav")).expect("decode");
    let host = cpal::default_host();
    let dev = host
        .output_devices()
        .unwrap()
        .find(|d| d.description().ok().is_some_and(|x| x.name() == device))
        .or_else(|| host.default_output_device())
        .expect("output device");
    let config = dev.default_output_config().unwrap();
    let rate = config.sample_rate();
    let ch = config.channels() as usize;
    // a little silence first, so the recording starts before the speech
    let mut data = vec![0f32; rate as usize / 2];
    data.extend(mindpalace_dictation::wav::resample(&pcm, 16_000, rate));
    let mut i = 0;
    let stream = dev
        .build_output_stream::<f32, _, _>(
            config.into(),
            move |out: &mut [f32], _| {
                for frame in out.chunks_mut(ch) {
                    let s = data.get(i).copied().unwrap_or(0.);
                    i += 1;
                    frame.fill(s);
                }
            },
            |e| eprintln!("play: {e}"),
            None,
        )
        .unwrap();
    stream.play().unwrap();
    stream
}

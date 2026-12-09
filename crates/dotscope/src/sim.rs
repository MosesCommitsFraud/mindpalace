#![allow(dead_code)]
//! Dot scope's simulation (ported verbatim from Hex, github.com/anomalyco/hex, MIT, (c) 2026 Christopher Langton;
//! `src/rune_hud/dot_scope/scope.rs` and the parts of `dot_scope.rs` it uses): steps the voice, the braided traces, and the
//! phosphor at a fixed 240 Hz and yields one (brightness, freshness) pair
//! per dot.

use std::f32::consts::{PI, TAU};

use crate::spring::{MORPH, REDUCED_FADE, Spec, Spring};

/// Dot scope's live parameters (Hex's `Tuning`, only what the simulation reads). Every default is Hex's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuning {
    pub columns: f32,
    pub rows: f32,
    pub spacing: f32,
    pub width: f32,
    pub processing_width: f32,
    pub height: f32,
    pub braid_speed: f32,
    pub helix_cycles: f32,
    pub gain: f32,
    pub response: f32,
    pub release: f32,
    pub history_speed: f32,
    pub phosphor: f32,
    pub glow: f32,
    pub shimmer_pass: f32,
    pub shimmer: f32,
    pub transition: f32,
    pub bounce: f32,
    pub auto_level: bool,
    pub auto_release: f32,
    pub noise_floor: f32,
    pub processing: Processing,
}

pub const MAX_ROWS: usize = 15;
pub const MAX_DOTS: usize = 1024;

impl Default for Tuning {
    fn default() -> Self {
        Self {
            columns: 43.0,
            rows: 9.0,
            spacing: 2.6,
            width: 112.0,
            processing_width: 76.0,
            height: 26.0,
            braid_speed: 1.0,
            helix_cycles: 1.6,
            gain: 1.0,
            response: 6.5,
            release: 0.15,
            history_speed: 150.0,
            phosphor: 0.6,
            glow: 1.0,
            shimmer_pass: 0.55,
            shimmer: 1.0,
            transition: MORPH.duration,
            bounce: MORPH.bounce,
            auto_level: true,
            auto_release: 3.0,
            noise_floor: -60.0,
            processing: Processing::Flow,
        }
    }
}

impl Tuning {
    pub fn columns_in(&self, room: f32, edge: f32) -> f32 {
        (((room - 2.0 * edge) / self.spacing + 1e-3).floor() + 1.0).max(1.0)
    }

    pub fn clamped(mut self) -> Self {
        self.columns = self.columns.clamp(3.0, 96.0).round();
        self.rows = self.rows.clamp(3.0, MAX_ROWS as f32).round();
        let rows = (MAX_DOTS / self.columns as usize).min(MAX_ROWS);
        self.rows = self.rows.min(rows as f32);
        self
    }
}

/// How Dot scope says "working" while a dictation transcribes and processes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Processing {
    Sweep,
    #[default]
    Flow,
    Pulse,
}

/// The prototype's level: −40 dB silent through −10 dB full. A laptop
/// microphone at talking distance peaks near −30 dB, so speech rarely
/// lit a third of it.
pub fn fixed_level(loudness: f32) -> f32 {
    ((loudness + 40.0) / 30.0).clamp(0.0, 1.0)
}

/// The quietest the speaker's peak may be thought to be, above the room.
const AUTO_MIN_SPAN: f32 = 16.0;
/// How far below the peak the level starts.
const AUTO_RANGE: f32 = 24.0;
/// How far above the room the level starts.
const AUTO_ROOM_MARGIN: f32 = 5.0;
const AUTO_ATTACK: f32 = 0.04;
const ROOM_FALL: f32 = 0.3;
const ROOM_RISE: f32 = 6.0;

/// A slow auto level: the loudest the speaker has recently been reads as
/// full and the room as silent, so a quiet microphone and a loud one move
/// the scope alike. The peak rises within 40 ms and falls back over
/// `release`; the room level falls to any quieter moment in 0.3 s and
/// creeps up over 6 s, so speech never becomes the room. The peak never
/// sits less than 16 dB above the room or `noise_floor`, so silence is
/// never boosted to full.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AutoLevel {
    peak: f32,
    room: f32,
}

impl Default for AutoLevel {
    /// A laptop microphone at talking distance: peaks near −30 dB over a
    /// room near −55 dB.
    fn default() -> Self {
        Self {
            peak: -30.0,
            room: -55.0,
        }
    }
}

impl AutoLevel {
    /// Steps `h` seconds at `loudness` dBFS and returns the 0–1 level.
    pub fn step(&mut self, loudness: f32, h: f32, release: f32, noise_floor: f32) -> f32 {
        let db = loudness.max(-120.0);
        let follow = |value: &mut f32, target: f32, time: f32| {
            *value += (target - *value) * (1.0 - (-h / time.max(1e-3)).exp());
        };
        let room_time = if db < self.room { ROOM_FALL } else { ROOM_RISE };
        follow(&mut self.room, db, room_time);
        let lowest = self.room.max(noise_floor) + AUTO_MIN_SPAN;
        if db > self.peak {
            follow(&mut self.peak, db, AUTO_ATTACK);
        } else {
            follow(&mut self.peak, lowest, release);
        }
        self.peak = self.peak.max(lowest);
        self.level(db, noise_floor)
    }

    /// Where `loudness` dBFS sits in the current window, 0 to 1, without
    /// learning from it.
    pub fn level(&self, loudness: f32, noise_floor: f32) -> f32 {
        let low = (self.room.max(noise_floor) + AUTO_ROOM_MARGIN).max(self.peak - AUTO_RANGE);
        ((loudness - low) / (self.peak - low).max(1.0)).clamp(0.0, 1.0)
    }

}


const STEP: f32 = 1.0 / 240.0;
const HISTORY: usize = 512;
const SAMPLES_PER_COLUMN: usize = 3;
const SPEEDS: [f32; 4] = [0.8, 1.25, 1.85, 2.6];
const BASE: [f32; 4] = [0.55, 0.42, 0.3, 0.2];
const SPATIAL: [f32; 4] = [1.4, 2.4, 3.8, 5.6];
const START_WIDTH: f32 = 30.0;
const ENTER: f32 = 0.42;
/// A crisp start's arrival (Labs › Liquid Glass HUD): the capsule is there,
/// sharp and whole, within a few frames.
const LAND: Spec = Spec::new(0.08, 0.0);
const WIPE: f32 = 0.3;
const PASS_INSET: f32 = 9.0;
const PHOSPHOR_HEAD: f32 = 0.15;
const BREATH_PERIOD: f32 = 5.5;
const HIDDEN_SCALE: f32 = 0.9;
const HIDDEN_SOFTNESS: f32 = 3.0;
/// How much the resting helix swells while Flow and Pulse work.
const WORK_HELIX: f32 = 2.6;
/// Flow's bands sit this far apart, as a share of the processing width.
const FLOW_SPACING: f32 = 0.7;
/// The recording carrier's slowest turn, Hz.
const CARRIER_REST: f32 = 0.14;
/// How long a Pulse ring takes to swell in, s.
const RING_BIRTH: f32 = 0.15;
/// How long Sweep's beam takes to fade where it is once done begins, s.
const BEAM_FADE: f32 = 0.14;

/// HUD Lab's synthetic voice: phrases of syllables at about 4.5 a second
/// with breaths between, as a 0–1 level.
pub fn demo_level(time: f32) -> f32 {
    const PHRASE: f32 = 2.4;
    const SPOKEN: f32 = 1.7;
    let phrase = (time / PHRASE).floor();
    let t = time - phrase * PHRASE;
    if t > SPOKEN {
        return 0.04;
    }
    let shape = (PI * t / SPOKEN).sin().powf(0.4);
    let rate = TAU * (4.3 + 0.6 * (phrase * 1.7).sin());
    let syllable = 0.5 + 0.5 * (rate * t + phrase).sin();
    let stress = 0.75 + 0.25 * (TAU * 1.1 * t + 2.0 * phrase).sin();
    (0.08 + 0.82 * shape * syllable.powf(1.6) * stress).clamp(0.0, 1.0)
}

/// [`demo_level`] as a laptop microphone at talking distance hears it:
/// breaths near −57 dB and stressed syllables near −32 dB, dBFS.
pub fn demo_loudness(time: f32) -> f32 {
    -58.0 + 28.0 * demo_level(time)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    Recording,
    Processing,
    Done,
    Failed,
}

/// What the HUD wants this frame.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    pub stage: Stage,
    pub visible: bool,
    /// The microphone's loudness, dBFS ([`super::loudness`]).
    pub loudness: f32,
    pub reduce_motion: bool,
}

/// The plate's pose and the field's global terms, for the shader.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub width: f32,
    pub height: f32,
    pub opacity: f32,
    pub scale: f32,
    pub softness: f32,
    pub cool: f32,
    pub fail: f32,
    pub glow: f32,
    pub grid: f32,
    pub live: f32,
    /// How far the plate has grown in, 0 hidden to 1 shown, past 1 as it
    /// bounces: what an island grows by.
    pub reveal: f32,
    /// The voice's smoothed 0–1 level while recording, else 0.
    pub level: f32,
    /// Seconds into the current stage, held at 0 with Reduce Motion: what
    /// the notch indicator's glyphs animate by.
    pub clock: f32,
    /// 1 once the dictation is done, else 0.
    pub done: f32,
    /// How far right of the plate's middle the dots' middle sits, pt: not 0
    /// only while a field held by one end is between whole columns
    /// ([`Scope::span`]).
    pub shift: f32,
}

/// The end of the field that stays where it is as its width changes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Hold {
    #[default]
    Middle,
    Left,
    Right,
}

#[derive(Clone, Copy, Default)]
struct Voice {
    level: f32,
    reservoir: f32,
    energy: f32,
    kick: f32,
    kick_velocity: f32,
    /// The prototype's 16 bands, all the level: Hex meters no spectrum.
    band: f32,
}

impl Voice {
    fn step(&mut self, raw: f32, h: f32) {
        let previous = self.level;
        let time = if raw > self.level { 0.035 } else { 0.095 };
        self.level += (raw - self.level) * (1.0 - (-h / time).exp());
        let rise = ((self.level - previous) / h).max(0.0);
        self.reservoir += (1.75 * self.level * self.level - self.reservoir / 1.8) * h;
        self.energy = 1.0 - (-self.reservoir * 1.45).exp();
        let (w, z) = (TAU * 1.3, 0.22);
        self.kick_velocity += (-w * w * self.kick - 2.0 * z * w * self.kick_velocity
            + 15.0 * rise
            + 2.2 * self.level)
            * h;
        self.kick += self.kick_velocity * h;
        let time = if raw > self.band { 0.025 } else { 0.14 };
        self.band += (raw - self.band) * (1.0 - (-h / time).exp());
    }
}

struct Trace {
    envelope: f32,
    amplitude: f32,
    amplitude_velocity: f32,
    glow_fast: f32,
    glow_spring: f32,
    glow_spring_velocity: f32,
    glow_slow: f32,
    glow: f32,
    phases: [f32; 4],
    history: Vec<f32>,
    head: usize,
}

impl Trace {
    fn new(phases: [f32; 4]) -> Self {
        Self {
            envelope: 0.0,
            amplitude: 0.0,
            amplitude_velocity: 0.0,
            glow_fast: 0.0,
            glow_spring: 0.0,
            glow_spring_velocity: 0.0,
            glow_slow: 0.0,
            glow: 0.0,
            phases,
            history: vec![0.0; HISTORY * 5],
            head: 0,
        }
    }

    fn tick(&mut self, voice: &Voice, live: f32, speed: f32, tuning: &Tuning, h: f32) {
        let follow = |value: &mut f32, target: f32, rise: f32, fall: f32| {
            let time = if target > *value { rise } else { fall };
            *value += (target - *value) * (1.0 - (-h / time).exp());
        };
        follow(&mut self.envelope, voice.level, 0.022, tuning.release);
        let (w, z) = (TAU * tuning.response, 0.52);
        self.amplitude_velocity +=
            (-w * w * (self.amplitude - self.envelope) - 2.0 * z * w * self.amplitude_velocity) * h;
        self.amplitude += self.amplitude_velocity * h;
        follow(&mut self.glow_fast, voice.level, 0.045, 0.13);
        let (gw, gz) = (TAU * 3.6, 0.5);
        self.glow_spring_velocity += (-gw * gw * (self.glow_spring - self.glow_fast)
            - 2.0 * gz * gw * self.glow_spring_velocity)
            * h;
        self.glow_spring += self.glow_spring_velocity * h;
        follow(&mut self.glow_slow, voice.level, 0.15, 0.7);
        let swell = 0.8 * (self.glow_spring - 0.25).max(0.0) + 0.04 * voice.kick.max(-0.5);
        self.glow = (swell.max(0.0) + 0.42 * self.glow_slow + 0.2 * voice.energy).min(1.15) * live;
        let go = 0.6 + 1.1 * (self.envelope * 1.6).min(1.0);
        for (phase, speed_hz) in self.phases.iter_mut().zip(SPEEDS) {
            *phase = (*phase + h * TAU * speed_hz * go * speed) % TAU;
        }
        // With flat bands each group is the mean, so the prototype's
        // `g / (mean + 0.06)` emphasis is the same for every component.
        let emphasis = 0.35 + 0.65 * (voice.band / (voice.band + 0.06)).min(2.0);
        let offset = self.head * 5;
        let amplitude = self.amplitude.max(0.0) * live;
        self.history[offset] = amplitude;
        for (c, base) in BASE.into_iter().enumerate() {
            self.history[offset + 1 + c] = amplitude * base * emphasis;
        }
        self.head = (self.head + 1) % HISTORY;
    }

    fn past(&self, delay: f32, channel: usize) -> f32 {
        let d = (delay / STEP).min((HISTORY - 2) as f32);
        let i = d.floor() as usize;
        let k = d - i as f32;
        let a = (self.head + 2 * HISTORY - 1 - i) % HISTORY;
        let b = (a + HISTORY - 1) % HISTORY;
        self.history[a * 5 + channel] * (1.0 - k) + self.history[b * 5 + channel] * k
    }
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn bump(d: f32, w: f32) -> f32 {
    (-(d / w) * (d / w)).exp()
}

/// From `start` moving at `speed` to rest at `end` as `t` goes 0 to 1 over
/// [`WIPE`]: a cubic Hermite, so done picks up the motion it interrupts.
fn hermite(start: f32, speed: f32, end: f32, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    let (t2, t3) = (t * t, t * t * t);
    (2.0 * t3 - 3.0 * t2 + 1.0) * start
        + (t3 - 2.0 * t2 + t) * WIPE * speed
        + (3.0 * t2 - 2.0 * t3) * end
}

fn pass_position(p: f32) -> f32 {
    0.5 - 0.5 * (PI * p.clamp(0.0, 1.0)).cos()
}

/// Flow's bands or Pulse's rings, as light along the plate.
#[derive(Clone, Copy)]
enum Working {
    /// Bands `spacing` apart, one at `offset`.
    Flow { offset: f32, spacing: f32 },
    /// Rings leaving the middle every `period` at `speed`, `time` in.
    Pulse { time: f32, period: f32, speed: f32 },
}

impl Working {
    /// 0–1 light at `x`, and how far toward the plate's ends it fades.
    fn light(self, x: f32, half_width: f32) -> f32 {
        match self {
            Working::Flow { offset, spacing } => {
                let d = (x - offset + spacing / 2.0).rem_euclid(spacing) - spacing / 2.0;
                bump(d, 7.0)
            }
            Working::Pulse {
                time,
                period,
                speed,
            } => {
                let d = x.abs();
                let mut light = 0.0;
                let mut age = time.rem_euclid(period);
                while age * speed < half_width + 12.0 && age <= time + 1e-4 {
                    let radius = age * speed;
                    // A ring swells in as it leaves the middle, never pops.
                    let fade = smoothstep(0.0, RING_BIRTH, age)
                        * (1.0 - 0.6 * smoothstep(0.3 * half_width, half_width, radius));
                    light += bump(d - radius, 6.0) * fade;
                    age += period;
                }
                light.min(1.0)
            }
        }
    }
}

/// How the trace is drawn this instant: the scanner that unfolds it, the
/// processing beam or the working light, or the done wipe.
enum Envelope {
    Enter {
        reach: f32,
        head: f32,
        unfold: f32,
    },
    /// Sweep: the beam over the ironed trace.
    Process {
        iron: f32,
        front: f32,
        head: f32,
    },
    /// Flow and Pulse: light travels through the turning braid.
    Work {
        working: Working,
        head: f32,
        swell: f32,
        half_width: f32,
    },
    /// Done, for every look: a front clears the field from the middle
    /// out as it collapses, while the light ahead of it fades. Sweep's
    /// ironed field is already dark (`field` 0), so only the fronts show,
    /// and its beam fades out where it was (`beam` at `beam_at`).
    Clear {
        front: f32,
        head: f32,
        beam: f32,
        beam_at: f32,
        field: f32,
        working: Working,
        glow: f32,
        swell: f32,
        half_width: f32,
    },
}

struct Scan {
    helix: f32,
    decay: f32,
    tail: f32,
    grid: f32,
    envelope: Envelope,
}

impl Scan {
    /// (amplitude, brightness, swell) at `x`.
    fn at(&self, x: f32) -> (f32, f32, f32) {
        match self.envelope {
            Envelope::Enter {
                reach,
                head,
                unfold,
            } => {
                let d = x.abs();
                let drawn =
                    unfold * (1.0 - smoothstep((reach - 14.0).max(0.0), reach.max(0.001), d));
                let amplitude = drawn
                    * (1.0 - smoothstep((reach - 22.0).max(0.0), (reach - 3.0).max(0.001), d));
                let beam = head * bump(d - reach, 6.0);
                let swell = 1.8 * unfold * (head / 2.8) * bump(d - (reach - 14.0).max(0.0), 14.0);
                (amplitude, amplitude + beam, swell)
            }
            Envelope::Process { iron, front, head } => {
                (iron, iron + head * bump(x - front, 5.0), 0.0)
            }
            Envelope::Work {
                working,
                head,
                swell,
                half_width,
            } => {
                let light = working.light(x, half_width);
                (1.0, 1.0 + head * light, swell * light)
            }
            Envelope::Clear {
                front,
                head,
                beam,
                beam_at,
                field,
                working,
                glow,
                swell,
                half_width,
            } => {
                let d = x.abs();
                let keep = field * smoothstep(front - 12.0, front - 2.0, d);
                let light = working.light(x, half_width);
                (
                    keep,
                    keep * (1.0 + glow * light)
                        + head * bump(d - front, 6.0)
                        + beam * bump(x - beam_at, 5.0),
                    keep * swell * light,
                )
            }
        }
    }
}

/// The Dot scope simulation.
pub struct Scope {
    tuning: Tuning,
    stage: Stage,
    elapsed: f32,
    /// How fast the done front was moving when done arrived, pt/s.
    speed_at_done: f32,
    /// How long it had processed when done arrived, s.
    done_from: f32,
    /// Flow's band offset, pt, travelling right while it works.
    flow_offset: f32,
    /// How far the carrier has handed its turn over to Flow's, 0–1.
    flow_turn: f32,
    auto: AutoLevel,
    /// The level the voice follows, 0–1, before the gain.
    level: f32,
    voices: [Voice; 2],
    traces: [Trace; 2],
    live: f32,
    carrier: f32,
    time: f32,
    steps: u64,
    pending: f32,
    reduce_motion: bool,
    columns: usize,
    rows: usize,
    /// The end the dots keep their places from when the columns change.
    hold: Hold,
    /// [`Pose::shift`].
    shift: f32,
    head: [Vec<f32>; 2],
    tail: [Vec<f32>; 2],
    dots: Vec<[f32; 2]>,
    ys: [Vec<f32>; 2],
    brightness: [Vec<f32>; 2],
    grid: f32,
    width: Spring,
    opacity: Spring,
    scale: Spring,
    softness: Spring,
    cool: Spring,
    fail: Spring,
    /// Whether a recording starts crisp (Labs › Liquid Glass HUD): the
    /// capsule lands at once and the field is live from its first frame,
    /// with no sweep to wait for.
    crisp_start: bool,
}

impl Scope {
    pub fn new(tuning: Tuning) -> Self {
        let mut scope = Self {
            tuning: tuning.clamped(),
            stage: Stage::Recording,
            elapsed: 0.0,
            speed_at_done: 0.0,
            done_from: 0.0,
            flow_offset: 0.0,
            flow_turn: 0.0,
            auto: AutoLevel::default(),
            level: 0.0,
            voices: [Voice::default(); 2],
            traces: [
                Trace::new([0.1, 1.7, 3.3, 4.6]),
                Trace::new([2.4, 0.6, 5.1, 1.9]),
            ],
            live: 0.0,
            carrier: 0.0,
            time: 0.0,
            steps: 0,
            pending: 0.0,
            reduce_motion: false,
            columns: 0,
            rows: 0,
            hold: Hold::Middle,
            shift: 0.0,
            head: [Vec::new(), Vec::new()],
            tail: [Vec::new(), Vec::new()],
            dots: Vec::new(),
            ys: [Vec::new(), Vec::new()],
            brightness: [Vec::new(), Vec::new()],
            grid: 0.0,
            width: Spring::at(START_WIDTH),
            opacity: Spring::at(0.0),
            scale: Spring::at(HIDDEN_SCALE),
            softness: Spring::at(HIDDEN_SOFTNESS),
            cool: Spring::at(0.0),
            fail: Spring::at(0.0),
            crisp_start: false,
        };
        scope.resize();
        scope
    }

    /// Starts a recording from nothing: the scanner unfolds the trace again.
    /// The auto level remembers the speaker.
    pub fn restart(&mut self, reduce_motion: bool) {
        let auto = self.auto;
        let crisp_start = self.crisp_start;
        *self = Self::new(self.tuning);
        self.auto = auto;
        self.crisp_start = crisp_start;
        if reduce_motion {
            self.scale.jump(1.0);
            self.softness.jump(0.0);
            self.width.jump(self.tuning.width);
        }
    }

    pub fn tune(&mut self, tuning: Tuning) {
        self.tuning = tuning.clamped();
        self.hold = Hold::Middle;
        self.shift = 0.0;
        self.resize();
    }

    /// Spreads the same field over `room` pt, holding its `hold` end where
    /// it is: the plate is `room` wide at once, with no spring of its own,
    /// and the dots are the whole columns that fit in it at the same
    /// spacing, counted from the held end. Every dot that stays keeps its
    /// place and its light, and a column that arrives is lit from the
    /// voice's history in the same step, so a field that follows a moving
    /// edge frame by frame is one field widening, never a second one
    /// unfolding from its middle.
    pub fn span(&mut self, room: f32, hold: Hold) {
        let columns = self.tuning.columns_in(room, 0.0);
        let tuning = Tuning {
            columns,
            width: room,
            processing_width: room,
            ..self.tuning
        }
        .clamped();
        let room = tuning.width;
        let lattice = (tuning.columns - 1.0) * tuning.spacing;
        let shift = match hold {
            Hold::Middle => 0.0,
            Hold::Left => (lattice - room) / 2.0,
            Hold::Right => (room - lattice) / 2.0,
        };
        if tuning == self.tuning && hold == self.hold && shift == self.shift {
            return;
        }
        self.tuning = tuning;
        self.hold = hold;
        self.shift = shift;
        self.width.jump(room);
        self.resize();
        // Draw the traces where they are now, without ageing the phosphor.
        self.beam(0.0);
    }

    pub fn tuning(&self) -> Tuning {
        self.tuning
    }

    /// Makes a recording's start crisp, or stock (Labs › Liquid Glass HUD).
    pub fn set_crisp_start(&mut self, crisp: bool) {
        self.crisp_start = crisp;
    }


    fn resize(&mut self) {
        let columns = self.tuning.columns as usize;
        let rows = self.tuning.rows as usize;
        if columns == self.columns && rows == self.rows {
            return;
        }
        // A dot that is still there keeps its phosphor: the columns count
        // from the held end and the rows from the middle.
        let (was_columns, was_rows) = (self.columns as isize, self.rows as isize);
        let across = match self.hold {
            Hold::Left => 0,
            Hold::Middle => (columns as isize - was_columns).div_euclid(2),
            Hold::Right => columns as isize - was_columns,
        };
        let down = (rows as isize - was_rows).div_euclid(2);
        let dots = columns * rows;
        let kept = |old: &[f32]| {
            let mut new = vec![0.0; dots];
            for (n, value) in new.iter_mut().enumerate() {
                let i = (n % columns) as isize - across;
                let j = (n / columns) as isize - down;
                if (0..was_columns).contains(&i) && (0..was_rows).contains(&j) {
                    *value = old[(j * was_columns + i) as usize];
                }
            }
            new
        };
        self.head = [kept(&self.head[0]), kept(&self.head[1])];
        self.tail = [kept(&self.tail[0]), kept(&self.tail[1])];
        let power: Vec<f32> = self.dots.iter().map(|dot| dot[0]).collect();
        let fresh: Vec<f32> = self.dots.iter().map(|dot| dot[1]).collect();
        self.dots = kept(&power)
            .into_iter()
            .zip(kept(&fresh))
            .map(|(power, fresh)| [power, fresh])
            .collect();
        self.columns = columns;
        self.rows = rows;
        let samples = (columns - 1) * SAMPLES_PER_COLUMN + 1;
        self.ys = [vec![0.0; samples], vec![0.0; samples]];
        self.brightness = [vec![0.0; samples], vec![0.0; samples]];
    }

    pub fn columns(&self) -> usize {
        self.columns
    }

    pub fn rows(&self) -> usize {
        self.rows
    }

    /// Each dot's (brightness, freshness), row by row.
    pub fn dots(&self) -> &[[f32; 2]] {
        &self.dots
    }

    pub fn pose(&self) -> Pose {
        Pose {
            width: self.width.x.max(self.tuning.height),
            height: self.tuning.height,
            opacity: self.opacity.x.clamp(0.0, 1.0),
            scale: self.scale.x.max(0.01),
            softness: self.softness.x.clamp(0.0, HIDDEN_SOFTNESS),
            cool: self.cool.x.clamp(0.0, 1.0),
            fail: self.fail.x.clamp(0.0, 1.0),
            glow: (self.traces[0].glow + self.traces[1].glow) / 2.0 * self.tuning.glow,
            grid: self.grid,
            live: self.live,
            reveal: ((self.scale.x - HIDDEN_SCALE) / (1.0 - HIDDEN_SCALE)).max(0.0),
            level: self.voices[0].level.clamp(0.0, 1.0),
            clock: if self.reduce_motion {
                0.0
            } else {
                self.elapsed
            },
            done: if self.stage == Stage::Done { 1.0 } else { 0.0 },
            shift: self.shift,
        }
    }

    /// Whether the scope has faded out after being hidden.
    pub fn settled(&self) -> bool {
        self.opacity.target == 0.0 && self.opacity.x < 0.002
    }

    /// Advances by `dt` seconds in fixed 240 Hz steps.
    pub fn advance(&mut self, dt: f32, frame: Frame) {
        if frame.stage != self.stage {
            if frame.stage == Stage::Done {
                self.arm_done();
            }
            if frame.stage == Stage::Processing {
                self.flow_offset = -self.width.x / 2.0 - 4.0;
            }
            self.stage = frame.stage;
            self.elapsed = 0.0;
        }
        self.reduce_motion = frame.reduce_motion;
        self.pending += dt.clamp(0.0, 0.25);
        while self.pending >= STEP {
            self.pending -= STEP;
            self.step(frame);
        }
    }

    fn step(&mut self, frame: Frame) {
        let h = STEP;
        let tuning = self.tuning;
        let recording = self.stage == Stage::Recording && frame.visible;
        let level = if recording {
            self.level = if tuning.auto_level {
                self.auto
                    .step(frame.loudness, h, tuning.auto_release, tuning.noise_floor)
            } else {
                fixed_level(frame.loudness)
            };
            (self.level * tuning.gain).clamp(0.0, 1.0)
        } else {
            self.level = 0.0;
            0.0
        };
        self.voices[0].step(level, h);
        self.voices[1].step(level * 0.85, h);
        let live_target = if recording { 1.0 } else { 0.0 };
        self.live += (live_target - self.live) * (1.0 - (-h / 0.55).exp());
        let speed = if frame.reduce_motion {
            0.0
        } else {
            tuning.braid_speed
        };
        for (trace, voice) in self.traces.iter_mut().zip(&self.voices) {
            trace.tick(voice, self.live, speed, &tuning, h);
        }
        let energy = self.voices[0].energy.max(self.voices[1].energy);
        let working = matches!(self.stage, Stage::Processing | Stage::Done);
        let flowing = working && tuning.processing == Processing::Flow;
        self.flow_turn +=
            (if flowing { 1.0 } else { 0.0 } - self.flow_turn) * (1.0 - (-h / 0.25).exp());
        if working {
            self.flow_offset += self.flow_speed() * h;
        }
        let rest = CARRIER_REST + 0.22 * energy;
        let turn = rest + (self.flow_turn_hz() - rest) * self.flow_turn;
        self.carrier = (self.carrier + h * TAU * turn * speed) % TAU;

        let width = match self.stage {
            Stage::Recording => tuning.width,
            Stage::Processing | Stage::Done => tuning.processing_width,
            Stage::Failed => self.width.target,
        };
        let cool = if matches!(self.stage, Stage::Processing | Stage::Done) {
            1.0
        } else {
            0.0
        };
        let fail = if self.stage == Stage::Failed {
            1.0
        } else {
            0.0
        };
        let shown = if frame.visible { 1.0 } else { 0.0 };
        let fade = Spec::new(tuning.transition, 0.0);
        let bouncy = Spec::new(tuning.transition, tuning.bounce);
        if frame.reduce_motion {
            self.width.jump(width);
            self.scale.jump(1.0);
            self.softness.jump(0.0);
            self.opacity.step_to(shown, REDUCED_FADE, h);
            self.cool.step_to(cool, REDUCED_FADE, h);
            self.fail.step_to(fail, REDUCED_FADE, h);
        } else {
            // A crisp recording's capsule lands; everything else, and its
            // leaving, eases as stock.
            let lands = self.crisp_start && frame.visible && self.stage == Stage::Recording;
            let (arrive, settle) = if lands { (LAND, LAND) } else { (fade, bouncy) };
            self.width.step_to(width, bouncy, h);
            self.opacity.step_to(shown, arrive, h);
            self.scale
                .step_to(if frame.visible { 1.0 } else { HIDDEN_SCALE }, settle, h);
            self.softness
                .step_to(if frame.visible { 0.0 } else { HIDDEN_SOFTNESS }, arrive, h);
            self.cool.step_to(cool, fade, h);
            self.fail.step_to(fail, fade, h);
        }

        self.elapsed += h;
        self.time += h;
        self.steps += 1;
        if self.steps.is_multiple_of(2) {
            self.beam(2.0 * h);
        }
    }

    /// One band or pulse per this many seconds.
    fn work_period(&self) -> f32 {
        2.0 * self.tuning.shimmer_pass.max(0.05)
    }

    fn flow_spacing(&self) -> f32 {
        FLOW_SPACING * self.tuning.processing_width
    }

    fn flow_speed(&self) -> f32 {
        self.flow_spacing() / self.work_period()
    }

    /// The carrier turn that moves the helix at Flow's band speed, Hz.
    fn flow_turn_hz(&self) -> f32 {
        self.flow_speed() * self.tuning.helix_cycles / self.width.x.max(1.0)
    }

    fn pulse_speed(&self) -> f32 {
        (self.tuning.processing_width / 2.0 + 12.0) / (1.4 * self.work_period())
    }

    fn working(&self, time: f32) -> Working {
        match self.tuning.processing {
            Processing::Pulse => Working::Pulse {
                time,
                period: self.work_period(),
                speed: self.pulse_speed(),
            },
            Processing::Sweep | Processing::Flow => Working::Flow {
                offset: self.flow_offset,
                spacing: self.flow_spacing(),
            },
        }
    }

    /// Done clears from the middle out for every look, its front already
    /// moving at the pulses' speed.
    fn arm_done(&mut self) {
        self.speed_at_done = 1.5 * self.pulse_speed();
        self.done_from = if self.stage == Stage::Processing {
            self.elapsed
        } else {
            0.0
        };
    }

    /// Sweep's beam strength `elapsed` into processing.
    fn process_head(&self, elapsed: f32) -> f32 {
        let pass = self.tuning.shimmer_pass.max(0.05);
        (2.2 + (PI * (elapsed / pass + 0.5)).sin().abs())
            * smoothstep(0.0, 0.14, elapsed)
            * self.tuning.shimmer
    }

    fn process_front(&self, elapsed: f32, width: f32) -> f32 {
        let pass = self.tuning.shimmer_pass.max(0.05);
        let position = 0.5 - 0.5 * (PI * (elapsed / pass + 0.5)).cos();
        -width / 2.0 + PASS_INSET + (width - 2.0 * PASS_INSET) * position
    }

    fn scan(&self, width: f32) -> Scan {
        let e = self.elapsed;
        let still = |helix: f32| Scan {
            helix,
            decay: 1.0,
            tail: 1.0,
            grid: 1.0,
            envelope: Envelope::Enter {
                reach: 1e4,
                head: 0.0,
                unfold: 1.0,
            },
        };
        match self.stage {
            Stage::Failed => still(1.0),
            _ if self.reduce_motion => still(1.0),
            // A crisp start shows the whole field at once: no sweep.
            Stage::Recording if self.crisp_start => still(1.0),
            Stage::Recording => Scan {
                helix: 1.0,
                decay: 1.0,
                tail: 1.0,
                grid: (e / 0.3).min(1.0),
                envelope: Envelope::Enter {
                    reach: (width / 2.0 + 12.0) * pass_position(e / ENTER),
                    head: 2.8 * (1.0 - smoothstep(0.08, ENTER, e)),
                    unfold: smoothstep(0.0, 0.1, e),
                },
            },
            Stage::Processing if self.tuning.processing != Processing::Sweep => {
                let enter = smoothstep(0.0, 0.35, e);
                Scan {
                    helix: 1.0 + (WORK_HELIX - 1.0) * enter,
                    decay: 1.0,
                    tail: 1.0,
                    grid: 1.0,
                    envelope: Envelope::Work {
                        working: self.working(e),
                        head: 2.5 * smoothstep(0.05, 0.3, e) * self.tuning.shimmer,
                        swell: 0.9 * enter,
                        half_width: width / 2.0,
                    },
                }
            }
            Stage::Done => {
                let target = width / 2.0 + 8.0;
                let front = hermite(0.0, self.speed_at_done, target, e / WIPE);
                // Sweep's ironed field stays flat and dark.
                let sweep = self.tuning.processing == Processing::Sweep;
                Scan {
                    helix: if sweep { 0.0 } else { WORK_HELIX },
                    decay: 1.0 - 0.6 * smoothstep(0.0, 0.12, e),
                    tail: 1.0 - smoothstep(0.0, 0.15, e),
                    grid: 1.0 - smoothstep(0.2, 0.4, e),
                    envelope: Envelope::Clear {
                        front,
                        head: 2.8 * smoothstep(0.0, 0.04, e) * (1.0 - smoothstep(0.22, 0.32, e)),
                        beam: if sweep && self.done_from > 0.0 {
                            self.process_head(self.done_from + e)
                                * (1.0 - smoothstep(0.0, BEAM_FADE, e))
                        } else {
                            0.0
                        },
                        beam_at: self.process_front(self.done_from + e, width),
                        field: if sweep { 0.0 } else { 1.0 },
                        working: self.working(self.done_from + e),
                        glow: if sweep { 0.0 } else { 2.5 }
                            * self.tuning.shimmer
                            * (1.0 - smoothstep(0.0, 0.18, e)),
                        swell: 0.9,
                        half_width: width / 2.0,
                    },
                }
            }
            Stage::Processing => {
                let iron = 1.0 - smoothstep(0.0, 0.28, e);
                let head = self.process_head(e);
                Scan {
                    helix: iron,
                    decay: 1.0,
                    tail: 1.0,
                    grid: 1.0,
                    envelope: Envelope::Process {
                        iron,
                        front: self.process_front(e, width),
                        head,
                    },
                }
            }
        }
    }

    /// Draws both traces into the dot field and decays the phosphor.
    fn beam(&mut self, hb: f32) {
        let (columns, rows) = (self.columns, self.rows);
        let sub = SAMPLES_PER_COLUMN;
        let samples = (columns - 1) * sub + 1;
        let pitch = self.tuning.spacing;
        let width = self.width.x.max(self.tuning.height);
        let scan = self.scan(width);
        self.grid = scan.grid;
        let mid = (rows as f32 - 1.0) / 2.0;
        let half = mid - 0.55;
        let breath = if self.reduce_motion {
            0.5
        } else {
            0.5 + 0.5 * (self.time * TAU / BREATH_PERIOD).sin()
        };
        let rest = (0.55 + 0.35 * breath) * (0.4 + 0.6 * self.live) * scan.helix;
        let half_width = width / 2.0;
        for k in 0..2 {
            let trace = &self.traces[k];
            let sign = if k == 0 { 1.0 } else { -1.0 };
            let ys = &mut self.ys[k];
            let brightness = &mut self.brightness[k];
            for s in 0..samples {
                let x = (s as f32 / sub as f32 - (columns as f32 - 1.0) / 2.0) * pitch + self.shift;
                if x.abs() > half_width {
                    ys[s] = mid;
                    brightness[s] = 0.0;
                    continue;
                }
                let (amplitude, bright, swell) = scan.at(x);
                let own = x.abs();
                let xn = (x + half_width) / width;
                let ends = smoothstep(-half_width + 3.0, -half_width + 17.0, x).min(smoothstep(
                    -half_width + 3.0,
                    -half_width + 17.0,
                    -x,
                ));
                let reach = 1.0 - 0.8 * smoothstep(14.0, half_width, own);
                let delay = own / self.tuning.history_speed;
                let a = trace.past(delay, 0);
                let mut spread = 0.0;
                for (c, (spatial, phase)) in SPATIAL.iter().zip(trace.phases).enumerate() {
                    spread += trace.past(delay, 1 + c) * (TAU * spatial * xn - phase).sin();
                }
                let helix = (rest + swell + half * 0.55 * a * reach)
                    * (TAU * self.tuning.helix_cycles * xn - self.carrier).sin();
                let y =
                    half * ((helix + half * 0.7 * spread * reach) / half).tanh() * ends * amplitude;
                ys[s] = mid - sign * y;
                let spatial = (0.3 + 0.7 * (a * 1.8).min(1.0)) * (0.45 + 0.55 * ends);
                brightness[s] = spatial * amplitude + 0.36 * (bright - amplitude).max(0.0);
            }
            for s in 0..samples {
                let slope =
                    (ys[(s + 1).min(samples - 1)] - ys[s.saturating_sub(1)]) * sub as f32 / 2.0;
                brightness[s] *= 1.0 - 0.55 + 0.55 / (1.0 + 0.22 * slope * slope).sqrt();
            }
        }

        let head_keep = (-hb / (PHOSPHOR_HEAD * scan.decay)).exp();
        let tail_keep = (-hb / (self.tuning.phosphor * scan.decay)).exp();
        let dx = 1.0 / sub as f32;
        for i in 0..columns {
            let s0 = i.saturating_sub(3) * sub;
            let s1 = ((i + 3) * sub).min(samples - 1);
            for j in 0..rows {
                let n = j * columns + i;
                let (mut now, mut total) = (0.0, 0.0);
                let mut lit = [0.0; 2];
                for (k, lit) in lit.iter_mut().enumerate() {
                    let ys = &self.ys[k];
                    let mut best = f32::MAX;
                    let mut nearest = i * sub;
                    for s in s0..s1 {
                        let ay = ys[s];
                        let dy = ys[s + 1] - ay;
                        let px = i as f32 - s as f32 * dx;
                        let py = j as f32 - ay;
                        let t = ((px * dx + py * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
                        let ex = px - t * dx;
                        let ey = py - t * dy;
                        let d2 = ex * ex + ey * ey;
                        if d2 < best {
                            best = d2;
                            nearest = s;
                        }
                    }
                    let brightness = self.brightness[k][nearest];
                    let on_beam = (-best / 0.25).exp();
                    let instant =
                        (on_beam + 0.5 * (-best.sqrt() / 0.8).exp()).min(1.2) * brightness;
                    let core = on_beam * brightness;
                    let head = &mut self.head[k][n];
                    *head = (*head * head_keep).max(core);
                    let tail = &mut self.tail[k][n];
                    *tail = (*tail * tail_keep).max(core);
                    let light = instant.max(*head).max(0.55 * scan.tail * *tail);
                    *lit = light;
                    now += instant;
                    total += light;
                }
                let power = 1.0 - (1.0 - lit[0].min(1.0)) * (1.0 - lit[1].min(1.0));
                self.dots[n] = [power.clamp(0.0, 1.0), (now / total.max(1e-4)).min(1.0)];
            }
        }
    }
}


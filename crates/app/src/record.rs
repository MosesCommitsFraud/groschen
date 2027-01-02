//! The microphone. What was said is sent to the server as WAV, 16 kHz, mono.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, mpsc};
use std::time::{Duration, Instant};

const RATE: u32 = 16_000;
/// Nobody describes a receipt for longer; whoever forgets to stop does not fill the memory.
pub const LONGEST: Duration = Duration::from_secs(180);

#[derive(Default)]
struct Shared {
    samples: Mutex<Vec<f32>>,
    /// Bits of the latest loudness, 0 to 1.
    level: AtomicU32,
    stop: AtomicBool,
    /// The microphone has gone away.
    broken: AtomicBool,
}

fn lock(s: &Shared) -> MutexGuard<'_, Vec<f32>> {
    s.samples.lock().unwrap_or_else(|e| e.into_inner())
}

/// Records as long as it lives. The stream stays on a thread of its own, because it cannot move between threads
/// everywhere.
pub struct Recorder {
    shared: Arc<Shared>,
    rate: u32,
    started: Instant,
}

fn explain(e: &cpal::Error) -> String {
    let s = e.to_string().to_lowercase();
    if s.contains("denied") || s.contains("access") || s.contains("permission") {
        if cfg!(windows) { "Kein Zugriff auf das Mikrofon. In den Windows-Einstellungen unter Datenschutz, Mikrofon den Zugriff für Desktop-Apps erlauben." } else { "Kein Zugriff auf das Mikrofon. In den Systemeinstellungen unter Datenschutz, Mikrofon erlauben." }.into()
    } else if s.contains("busy") || s.contains("in use") {
        "Ein anderes Programm benutzt das Mikrofon gerade.".into()
    } else {
        format!("Die Aufnahme hat nicht geklappt ({e}).")
    }
}

impl Recorder {
    /// Opens the microphone with this name, or the one the system prefers if it is empty or not there. Returns when it runs, which can take seconds the first time.
    pub fn start(name: String) -> Result<Self, String> {
        let shared = Arc::new(Shared::default());
        let (tx, rx) = mpsc::channel();
        let s = shared.clone();
        std::thread::spawn(move || match open(&s, &name) {
            Ok((stream, rate)) => {
                if tx.send(Ok(rate)).is_ok() {
                    while !s.stop.load(Ordering::Relaxed) {
                        std::thread::sleep(Duration::from_millis(20));
                    }
                }
                drop(stream);
            }
            Err(e) => drop(tx.send(Err(e))),
        });
        match rx.recv_timeout(Duration::from_secs(40)) {
            Ok(rate) => Ok(Self { shared, rate: rate?, started: Instant::now() }),
            Err(_) => {
                shared.stop.store(true, Ordering::Relaxed);
                Err("Das Mikrofon antwortet nicht.".into())
            }
        }
    }

    /// Records nothing, for the preview.
    pub fn silent() -> Self {
        let shared = Arc::new(Shared::default());
        lock(&shared).resize(RATE as usize * 2, 0.);
        shared.level.store(0.6f32.to_bits(), Ordering::Relaxed);
        Self { shared, rate: RATE, started: Instant::now() }
    }

    /// 0 to 1.
    pub fn level(&self) -> f32 {
        f32::from_bits(self.shared.level.load(Ordering::Relaxed))
    }

    pub fn time(&self) -> Duration {
        self.started.elapsed()
    }

    pub fn is_over(&self) -> bool {
        self.time() > LONGEST || self.shared.broken.load(Ordering::Relaxed)
    }

    /// Everything so far, to be turned into a WAV elsewhere: that takes a moment.
    pub fn so_far(&self) -> Recording {
        Recording { samples: lock(&self.shared).clone(), rate: self.rate }
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        self.shared.stop.store(true, Ordering::Relaxed);
    }
}

fn name_of(d: &cpal::Device) -> Option<String> {
    d.description().ok().map(|d| d.name().to_string())
}

/// Their names, as the system has them.
pub fn microphones() -> Vec<String> {
    let mut all: Vec<String> = cpal::default_host().input_devices().map(|l| l.filter_map(|d| name_of(&d)).collect()).unwrap_or_default();
    all.sort();
    all.dedup();
    all
}

fn open(shared: &Arc<Shared>, name: &str) -> Result<(cpal::Stream, u32), String> {
    let host = cpal::default_host();
    let wanted = if name.is_empty() { None } else { host.input_devices().ok().and_then(|mut l| l.find(|d| name_of(d).as_deref() == Some(name))) };
    let device = wanted.or_else(|| host.default_input_device()).ok_or("Kein Mikrofon gefunden.")?;
    let config = device.default_input_config().map_err(|e| explain(&e))?;
    let (channels, rate, format) = (config.channels().max(1) as usize, config.sample_rate(), config.sample_format());
    let config: cpal::StreamConfig = config.into();
    macro_rules! stream {
        ($t:ty, $to:expr) => {{
            let (s, gone) = (shared.clone(), shared.clone());
            device.build_input_stream::<$t, _, _>(
                config,
                move |data: &[$t], _: &cpal::InputCallbackInfo| {
                    let to = $to;
                    let mono: Vec<f32> = data.chunks(channels).map(|f| f.iter().map(|x| to(*x)).sum::<f32>() / f.len() as f32).collect();
                    s.level.store(level(&mono).to_bits(), Ordering::Relaxed);
                    lock(&s).extend(mono);
                },
                move |_| gone.broken.store(true, Ordering::Relaxed),
                None,
            )
        }};
    }
    let stream = match format {
        cpal::SampleFormat::F32 => stream!(f32, |x: f32| x),
        cpal::SampleFormat::I16 => stream!(i16, |x: i16| x as f32 / 32_768.),
        cpal::SampleFormat::I32 => stream!(i32, |x: i32| x as f32 / 2_147_483_648.),
        cpal::SampleFormat::U16 => stream!(u16, |x: u16| (x as f32 - 32_768.) / 32_768.),
        cpal::SampleFormat::F64 => stream!(f64, |x: f64| x as f32),
        f => return Err(format!("Das Mikrofon liefert ein unbekanntes Format ({f}).")),
    }
    .map_err(|e| explain(&e))?;
    stream.play().map_err(|e| explain(&e))?;
    Ok((stream, rate))
}

/// From silence, at -60 dB, to as loud as possible.
fn level(samples: &[f32]) -> f32 {
    let power = samples.iter().map(|s| s * s).sum::<f32>() / samples.len().max(1) as f32;
    if power <= 0. { 0. } else { ((10. * power.log10() + 60.) / 60.).clamp(0., 1.) }
}

pub struct Recording {
    samples: Vec<f32>,
    rate: u32,
}

impl Recording {
    /// Whether anything can be understood in it at all.
    pub fn is_useful(&self) -> bool {
        self.samples.len() as u32 > self.rate / 2
    }

    pub fn wav(&self) -> Vec<u8> {
        let s = resample(&self.samples, self.rate);
        let len = s.len() as u32 * 2;
        let mut v = Vec::with_capacity(44 + len as usize);
        v.extend(b"RIFF");
        v.extend((36 + len).to_le_bytes());
        v.extend(b"WAVEfmt ");
        v.extend(16u32.to_le_bytes());
        // PCM, one channel
        v.extend([1, 0, 1, 0]);
        v.extend(RATE.to_le_bytes());
        v.extend((RATE * 2).to_le_bytes());
        // bytes per sample, bits per sample
        v.extend([2, 0, 16, 0]);
        v.extend(b"data");
        v.extend(len.to_le_bytes());
        v.extend(s.iter().flat_map(|x| ((x.clamp(-1., 1.) * 32_767.) as i16).to_le_bytes()));
        v
    }
}

/// Good enough for speech: averages what a new sample covers, or draws a line between two old ones.
fn resample(from: &[f32], rate: u32) -> Vec<f32> {
    if rate == RATE || from.is_empty() {
        return from.to_vec();
    }
    let ratio = rate as f64 / RATE as f64;
    (0..(from.len() as f64 / ratio) as usize)
        .map(|i| {
            let x = i as f64 * ratio;
            let a = (x as usize).min(from.len() - 1);
            if ratio > 1. {
                let part = &from[a..((x + ratio) as usize).clamp(a + 1, from.len())];
                part.iter().sum::<f32>() / part.len() as f32
            } else {
                from[a] + (from[(a + 1).min(from.len() - 1)] - from[a]) * x.fract() as f32
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_server_gets_16_khz_from_every_microphone() {
        for rate in [8_000, 16_000, 44_100, 48_000] {
            let samples: Vec<f32> = (0..rate).map(|i| (i as f32 / rate as f32 * 440. * std::f32::consts::TAU).sin() * 0.5).collect();
            let w = Recording { samples, rate }.wav();
            assert!((w.len() as i64 - 44 - 32_000).abs() <= 4, "{rate}: {}", w.len());
            assert_eq!(w.len() as u32 - 8, u32::from_le_bytes(w[4..8].try_into().unwrap()));
            let crossings = w[44..].as_chunks::<2>().0.iter().map(|b| i16::from_le_bytes(*b)).collect::<Vec<_>>().windows(2).filter(|p| p[0] < 0 && p[1] >= 0).count();
            assert!((438..=441).contains(&crossings), "{rate}: {crossings}");
        }
    }

    #[test]
    fn loudness() {
        assert_eq!((level(&[]), level(&[0.; 9]), level(&[1.; 9])), (0., 0., 1.));
        assert!((level(&[0.1; 50]) - 2. / 3.).abs() < 1e-3);
    }
}

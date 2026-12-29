//! The sound played when a clip is saved, so you know it worked without
//! leaving the game.
//!
//! Sounds are decoded once (ffmpeg, so any audio file works) and kept in
//! memory; playing one opens the default output for as long as it lasts.
//! Desktop capture leaves out what HasteClip plays, so as it plays the cue is
//! also handed to the sources recording HasteClip' sound
//! (`capture::sources::own_sound`), unless that's turned off: like any other
//! app's sound, it's in the clips saved after it.

use std::collections::HashMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

use crate::settings::{CustomSound, SaveSound};

/// Quiet Glass: the old horse/chime demos are gone. These four original,
/// soft synthesised cues were selected from the audition batch and embedded
/// in the executable; user-loaded sounds remain available beside them.
pub const BUILTIN: [(&str, &str); 4] = [
    ("glass-dawn", "玻璃晨露"),
    ("warm-mallet", "暖木轻叩"),
    ("starlight-arp", "星光琶音"),
    ("soft-success", "轻声完成"),
];

const GLASS_DAWN: &[u8] = include_bytes!("../assets/sounds/glass-dawn.wav");
const WARM_MALLET: &[u8] = include_bytes!("../assets/sounds/warm-mallet.wav");
const STARLIGHT_ARP: &[u8] = include_bytes!("../assets/sounds/starlight-arp.wav");
const SOFT_SUCCESS: &[u8] = include_bytes!("../assets/sounds/soft-success.wav");

fn builtin_audio(id: &str) -> Option<&'static [u8]> {
    match id {
        "glass-dawn" => Some(GLASS_DAWN),
        "warm-mallet" => Some(WARM_MALLET),
        "starlight-arp" => Some(STARLIGHT_ARP),
        "soft-success" => Some(SOFT_SUCCESS),
        _ => None,
    }
}
/// Decoded sounds are stereo f32 at this rate.
const RATE: u32 = 48_000;
/// Longer sounds are cut off: it's a cue, not a song.
const MAX_SECONDS: f64 = 5.0;

type Pcm = Arc<Vec<f32>>;

fn cache() -> &'static Mutex<HashMap<String, Pcm>> {
    static CACHE: OnceLock<Mutex<HashMap<String, Pcm>>> = OnceLock::new();
    CACHE.get_or_init(Default::default)
}

/// The clip-saved sound, if it's on.
pub fn play_saved(cfg: &SaveSound) {
    // A demo recording or a muted test instance (`HASTECLIP_MUTE`) stays quiet.
    if cfg.enabled && !crate::player::dev_muted() && !crate::demo::on() {
        play(&cfg.sound, cfg.volume, cfg.recorded);
    }
}

/// Play `sound` (a built-in id or `file:<path>`) at `volume` (0..=1), in the
/// background; `recorded`, also into recordings.
pub fn play(sound: &str, volume: f32, recorded: bool) {
    if sound.is_empty() {
        return;
    }
    let sound = sound.to_owned();
    std::thread::spawn(move || {
        if let Ok(pcm) = pcm(&sound) {
            if let Err(e) = output(&pcm, gain(volume), recorded) {
                eprintln!("clip sound: {e}");
            }
        }
    });
}

/// Decode `sound` ahead of time so the first save plays without a delay.
pub fn preload(sound: &str) {
    if sound.is_empty() {
        return;
    }
    let sound = sound.to_owned();
    std::thread::spawn(move || {
        let _ = pcm(&sound);
    });
}

/// Slider position to gain: squared, so the slider feels even to the ear.
pub fn gain(volume: f32) -> f32 {
    let v = volume.clamp(0.0, 1.0);
    v * v
}

/// Add a sound file: check it plays, then copy it into HasteClip' sounds
/// folder so it keeps working if the original is moved.
pub fn add_custom(from: &Path, existing: &[CustomSound]) -> Result<CustomSound, String> {
    decode(Source::File(from)).map_err(|e| format!("Couldn't read that sound: {e}"))?;
    let dir = sounds_dir().ok_or("No settings folder")?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let stem = from.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Sound".into());
    let ext = from.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
    let mut dest = dir.join(format!("{stem}.{ext}"));
    let mut n = 2;
    while dest.exists() {
        dest = dir.join(format!("{stem} ({n}).{ext}"));
        n += 1;
    }
    std::fs::copy(from, &dest).map_err(|e| format!("Couldn't copy the sound: {e}"))?;
    let mut name = stem.clone();
    let mut n = 2;
    while existing.iter().any(|c| c.name == name) {
        name = format!("{stem} ({n})");
        n += 1;
    }
    Ok(CustomSound { name, file: dest })
}

/// Forget an added sound and delete its copy.
pub fn remove_custom(sound: &CustomSound) {
    if sounds_dir().is_some_and(|d| sound.file.starts_with(d)) {
        let _ = std::fs::remove_file(&sound.file);
    }
    if let Ok(mut c) = cache().lock() {
        c.remove(&id_of(sound));
    }
}

pub fn id_of(sound: &CustomSound) -> String {
    format!("file:{}", sound.file.display())
}

fn sounds_dir() -> Option<PathBuf> {
    // Development / isolated testing can redirect user-provided sounds away
    // from the real profile. Normal runs never set this.
    if let Some(dir) = std::env::var_os("HASTECLIP_SOUNDS_DIR") {
        return Some(PathBuf::from(dir));
    }
    dirs::config_dir().map(|d| d.join("hasteclip").join("sounds"))
}

enum Source<'a> {
    Bytes(&'a [u8]),
    File(&'a Path),
}

fn pcm(sound: &str) -> Result<Pcm, String> {
    if sound.is_empty() {
        return Err("尚未添加提示音".into());
    }
    if let Some(p) = cache().lock().ok().and_then(|c| c.get(sound).cloned()) {
        return Ok(p);
    }
    // Only the four explicit embedded cues or a real user file decode. Old
    // horse/chime ids (and files removed from disk) stay quiet: no hidden
    // fallback could surprise the user with a sound they deleted.
    let bytes = builtin_audio(sound);
    let Some(path) = sound.strip_prefix("file:") else {
        let Some(bytes) = bytes else { return Err("没有可用的提示音".into()) };
        let pcm = Arc::new(decode(Source::Bytes(bytes))?);
        if let Ok(mut c) = cache().lock() {
            c.insert(sound.to_owned(), pcm.clone());
        }
        return Ok(pcm);
    };
    let pcm = Arc::new(decode(Source::File(Path::new(path)))?);
    if let Ok(mut c) = cache().lock() {
        c.insert(sound.to_owned(), pcm.clone());
    }
    Ok(pcm)
}

/// Any audio ffmpeg reads, as stereo f32 at [`RATE`], at most [`MAX_SECONDS`].
fn decode(src: Source) -> Result<Vec<f32>, String> {
    let mut cmd = media::ffmpeg();
    cmd.args(["-hide_banner", "-loglevel", "error", "-i"]);
    match src {
        Source::Bytes(_) => cmd.arg("pipe:0"),
        Source::File(p) => cmd.arg(p),
    };
    let mut child = cmd
        .args(["-vn", "-t", &MAX_SECONDS.to_string(), "-ac", "2", "-ar", &RATE.to_string(), "-f", "f32le", "-"])
        .stdin(if matches!(src, Source::Bytes(_)) { Stdio::piped() } else { Stdio::null() })
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("ffmpeg: {e}"))?;
    let writer = match src {
        Source::Bytes(b) => {
            let mut stdin = child.stdin.take().ok_or("no ffmpeg input")?;
            let bytes = b.to_vec();
            Some(std::thread::spawn(move || {
                let _ = stdin.write_all(&bytes);
            }))
        }
        Source::File(_) => None,
    };
    let mut out = Vec::new();
    child.stdout.take().ok_or("no ffmpeg output")?.read_to_end(&mut out).map_err(|e| e.to_string())?;
    let _ = child.wait();
    if let Some(w) = writer {
        let _ = w.join();
    }
    if out.len() < 8 {
        return Err("no audio in it".into());
    }
    Ok(out.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect())
}

/// Play `pcm` once on the default output and wait for it to finish.
fn output(pcm: &Pcm, gain: f32, recorded: bool) -> Result<(), String> {
    let device = cpal::default_host().default_output_device().ok_or("no audio output device")?;
    let supported = device.default_output_config().map_err(|e| e.to_string())?;
    let channels = supported.channels() as usize;
    let out_rate = supported.sample_rate() as f64;
    let config = cpal::StreamConfig { channels: supported.channels(), sample_rate: supported.sample_rate(), buffer_size: cpal::BufferSize::Default };
    let step = RATE as f64 / out_rate;
    let frames = pcm.len() / 2;
    let gain = if crate::player::dev_muted() { 0.0 } else { gain };
    let data = pcm.clone();
    let mut pos = 0.0f64;
    let mut recorded = recorded.then(capture::sources::own_sound::Playing::start);
    let stream = device
        .build_output_stream::<f32, _, _>(
            config,
            move |out: &mut [f32], _| {
                let from = (pos as usize).min(frames);
                for frame in out.chunks_mut(channels) {
                    let i = pos as usize;
                    let (l, r) = if i < frames { (data[i * 2] * gain, data[i * 2 + 1] * gain) } else { (0.0, 0.0) };
                    match channels {
                        1 => frame[0] = (l + r) * 0.5,
                        _ => {
                            frame[0] = l;
                            frame[1] = r;
                            frame[2..].fill(0.0);
                        }
                    }
                    pos += step;
                }
                let to = (pos as usize).min(frames);
                if let Some(recorded) = recorded.as_mut().filter(|_| to > from) {
                    let played: Vec<f32> = data[from * 2..to * 2].iter().map(|x| x * gain).collect();
                    recorded.push(&played);
                }
            },
            |e| eprintln!("clip sound output: {e}"),
            None,
        )
        .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    std::thread::sleep(Duration::from_secs_f64(frames as f64 / RATE as f64 + 0.25));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_builtins_decode_and_old_ids_stay_quiet() {
        assert_eq!(BUILTIN.iter().map(|(id, _)| *id).collect::<Vec<_>>(), ["glass-dawn", "warm-mallet", "starlight-arp", "soft-success"]);
        for (id, name) in BUILTIN {
            let pcm = pcm(id).expect("new embedded cue decodes");
            let secs = pcm.len() as f64 / 2.0 / RATE as f64;
            assert!((0.6..=1.7).contains(&secs), "{name}: {secs}s");
            assert!(pcm.iter().any(|x| x.abs() > 0.01), "{name} is silent");
            assert!(pcm.iter().all(|x| x.abs() <= 1.0), "{name} clips");
        }
        assert!(pcm("horse").is_err());
        assert!(pcm("chime").is_err());
    }
}

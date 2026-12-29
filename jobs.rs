use serde_json::Value;
use std::fs::{self, OpenOptions};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use url::Url;

#[derive(Clone, Debug)]
pub enum JobEvent {
    Progress(f64, String),
    Finished(String),
    Failed(String),
    Cancelled,
}

#[derive(Clone, Default)]
pub struct JobControl {
    pub child: Arc<Mutex<Option<Child>>>,
    pub cancelled: Arc<AtomicBool>,
}

impl JobControl {
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::SeqCst);
        if let Ok(mut child) = self.child.lock() {
            if let Some(child) = child.as_mut() {
                let _ = child.kill();
            }
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DownloadFormat {
    Mp4,
    M4a,
    Flac,
}

#[derive(Clone, Debug)]
pub struct ConversionPreset {
    pub key: &'static str,
    pub label: &'static str,
    pub category: &'static str,
    pub extension: &'static str,
    pub muxer: &'static str,
    video_encoder: Option<&'static str>,
    audio_encoder: Option<&'static str>,
    pub video_bitrate: Option<&'static str>,
    pub audio_bitrate: Option<&'static str>,
}

#[derive(Clone, Copy, Debug)]
struct PresetCandidate {
    key: &'static str,
    label: &'static str,
    category: &'static str,
    extension: &'static str,
    muxer: &'static str,
    video_encoders: &'static [&'static str],
    audio_encoders: &'static [&'static str],
    video_bitrate: Option<&'static str>,
    audio_bitrate: Option<&'static str>,
}

impl ConversionPreset {
    pub fn video_encoder(&self) -> Option<&'static str> {
        self.video_encoder
    }

    pub fn audio_encoder(&self) -> Option<&'static str> {
        self.audio_encoder
    }
}

const PRESET_CANDIDATES: &[PresetCandidate] = &[
    PresetCandidate {
        key: "mp4",
        label: "Video · MP4",
        category: "video",
        extension: ".mp4",
        muxer: "mp4",
        video_encoders: &["libx264", "mpeg4"],
        audio_encoders: &["aac"],
        video_bitrate: None,
        audio_bitrate: Some("192k"),
    },
    PresetCandidate {
        key: "mov",
        label: "Video · MOV",
        category: "video",
        extension: ".mov",
        muxer: "mov",
        video_encoders: &["libx264", "mpeg4"],
        audio_encoders: &["aac", "ac3"],
        video_bitrate: None,
        audio_bitrate: Some("192k"),
    },
    PresetCandidate {
        key: "mkv",
        label: "Video · MKV",
        category: "video",
        extension: ".mkv",
        muxer: "matroska",
        video_encoders: &["libx264", "mpeg4"],
        audio_encoders: &["aac", "ac3", "mp2"],
        video_bitrate: None,
        audio_bitrate: Some("192k"),
    },
    PresetCandidate {
        key: "avi",
        label: "Video · AVI",
        category: "video",
        extension: ".avi",
        muxer: "avi",
        video_encoders: &["mpeg4", "libxvid"],
        audio_encoders: &["libmp3lame", "libshine", "mp2", "aac"],
        video_bitrate: None,
        audio_bitrate: Some("192k"),
    },
    PresetCandidate {
        key: "3gp",
        label: "Video · 3GP",
        category: "video",
        extension: ".3gp",
        muxer: "3gp",
        video_encoders: &["mpeg4", "h263"],
        audio_encoders: &["aac"],
        video_bitrate: None,
        audio_bitrate: Some("128k"),
    },
    PresetCandidate {
        key: "flv",
        label: "Video · FLV",
        category: "video",
        extension: ".flv",
        muxer: "flv",
        video_encoders: &["flv", "h263"],
        audio_encoders: &["libmp3lame", "aac"],
        video_bitrate: None,
        audio_bitrate: Some("128k"),
    },
    PresetCandidate {
        key: "mpeg",
        label: "Video · MPEG",
        category: "video",
        extension: ".mpg",
        muxer: "mpeg",
        video_encoders: &["mpeg2video", "mpeg1video"],
        audio_encoders: &["mp2", "ac3"],
        video_bitrate: None,
        audio_bitrate: Some("192k"),
    },
    PresetCandidate {
        key: "mpegts",
        label: "Video · MPEG-TS",
        category: "video",
        extension: ".ts",
        muxer: "mpegts",
        video_encoders: &["mpeg2video", "mpeg4"],
        audio_encoders: &["aac", "mp2", "ac3"],
        video_bitrate: None,
        audio_bitrate: Some("192k"),
    },
    PresetCandidate {
        key: "webm",
        label: "Video · WebM",
        category: "video",
        extension: ".webm",
        muxer: "webm",
        video_encoders: &["libvpx-vp9", "libvpx"],
        audio_encoders: &["libopus", "libvorbis"],
        video_bitrate: Some("2M"),
        audio_bitrate: Some("128k"),
    },
    PresetCandidate {
        key: "m4a",
        label: "Audio · M4A (AAC)",
        category: "audio",
        extension: ".m4a",
        muxer: "ipod",
        video_encoders: &[],
        audio_encoders: &["aac"],
        video_bitrate: None,
        audio_bitrate: Some("192k"),
    },
    PresetCandidate {
        key: "aac",
        label: "Audio · AAC",
        category: "audio",
        extension: ".aac",
        muxer: "adts",
        video_encoders: &[],
        audio_encoders: &["aac"],
        video_bitrate: None,
        audio_bitrate: Some("192k"),
    },
    PresetCandidate {
        key: "mp3",
        label: "Audio · MP3",
        category: "audio",
        extension: ".mp3",
        muxer: "mp3",
        video_encoders: &[],
        audio_encoders: &["libmp3lame", "libshine"],
        video_bitrate: None,
        audio_bitrate: Some("192k"),
    },
    PresetCandidate {
        key: "flac",
        label: "Audio · FLAC",
        category: "audio",
        extension: ".flac",
        muxer: "flac",
        video_encoders: &[],
        audio_encoders: &["flac"],
        video_bitrate: None,
        audio_bitrate: None,
    },
    PresetCandidate {
        key: "wav",
        label: "Audio · WAV",
        category: "audio",
        extension: ".wav",
        muxer: "wav",
        video_encoders: &[],
        audio_encoders: &["pcm_s16le"],
        video_bitrate: None,
        audio_bitrate: None,
    },
    PresetCandidate {
        key: "ogg",
        label: "Audio · OGG Vorbis",
        category: "audio",
        extension: ".ogg",
        muxer: "ogg",
        video_encoders: &[],
        audio_encoders: &["libvorbis", "vorbis"],
        video_bitrate: None,
        audio_bitrate: Some("192k"),
    },
    PresetCandidate {
        key: "opus",
        label: "Audio · Opus",
        category: "audio",
        extension: ".opus",
        muxer: "opus",
        video_encoders: &[],
        audio_encoders: &["libopus"],
        video_bitrate: None,
        audio_bitrate: Some("128k"),
    },
    PresetCandidate {
        key: "ac3",
        label: "Audio · AC-3",
        category: "audio",
        extension: ".ac3",
        muxer: "ac3",
        video_encoders: &[],
        audio_encoders: &["ac3", "ac3_fixed"],
        video_bitrate: None,
        audio_bitrate: Some("192k"),
    },
    PresetCandidate {
        key: "aiff",
        label: "Audio · AIFF",
        category: "audio",
        extension: ".aiff",
        muxer: "aiff",
        video_encoders: &[],
        audio_encoders: &["pcm_s16be"],
        video_bitrate: None,
        audio_bitrate: None,
    },
    PresetCandidate {
        key: "alac",
        label: "Audio · ALAC",
        category: "audio",
        extension: ".m4a",
        muxer: "ipod",
        video_encoders: &[],
        audio_encoders: &["alac"],
        video_bitrate: None,
        audio_bitrate: None,
    },
    PresetCandidate {
        key: "wma",
        label: "Audio · WMA",
        category: "audio",
        extension: ".wma",
        muxer: "asf",
        video_encoders: &[],
        audio_encoders: &["wmav2"],
        video_bitrate: None,
        audio_bitrate: Some("192k"),
    },
    PresetCandidate {
        key: "mp2",
        label: "Audio · MP2",
        category: "audio",
        extension: ".mp2",
        muxer: "mp2",
        video_encoders: &[],
        audio_encoders: &["mp2", "libtwolame"],
        video_bitrate: None,
        audio_bitrate: Some("192k"),
    },
    PresetCandidate {
        key: "caf",
        label: "Audio · CAF",
        category: "audio",
        extension: ".caf",
        muxer: "caf",
        video_encoders: &[],
        audio_encoders: &["pcm_s16le"],
        video_bitrate: None,
        audio_bitrate: None,
    },
    PresetCandidate {
        key: "au",
        label: "Audio · AU",
        category: "audio",
        extension: ".au",
        muxer: "au",
        video_encoders: &[],
        audio_encoders: &["pcm_s16be"],
        video_bitrate: None,
        audio_bitrate: None,
    },
];

pub fn validate_http_url(value: &str) -> Result<String, String> {
    let cleaned = value.trim();
    if cleaned.contains('\r') || cleaned.contains('\n') {
        return Err("The URL must be a single line.".to_owned());
    }
    let parsed = Url::parse(cleaned).map_err(|_| "Enter a valid URL.".to_owned())?;
    if !matches!(parsed.scheme(), "http" | "https") || parsed.host_str().is_none() {
        return Err("Enter a URL starting with http:// or https://".to_owned());
    }
    Ok(cleaned.to_owned())
}

pub fn append_url_history(url: &str) -> Result<PathBuf, String> {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .ok_or_else(|| "Home directory is not available.".to_owned())?;
    let directory = home.join("Geng-Ultimate").join("URL_Link");
    fs::create_dir_all(&directory)
        .map_err(|e| format!("Could not create link history folder: {e}"))?;
    let path = directory.join("URL.txt");
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| format!("Could not save URL history: {e}"))?;
    writeln!(file, "{url}").map_err(|e| format!("Could not save URL history: {e}"))?;
    Ok(path)
}

pub fn discover_conversion_presets() -> Vec<ConversionPreset> {
    discover_conversion_presets_with("ffmpeg")
}

fn discover_conversion_presets_with(ffmpeg: &str) -> Vec<ConversionPreset> {
    let encoders_output = Command::new(ffmpeg)
        .args(["-hide_banner", "-encoders"])
        .output();
    let muxers_output = Command::new(ffmpeg)
        .args(["-hide_banner", "-muxers"])
        .output();
    let (Ok(encoders_output), Ok(muxers_output)) = (encoders_output, muxers_output) else {
        return Vec::new();
    };
    let encoders_text = format!(
        "{}{}",
        String::from_utf8_lossy(&encoders_output.stdout),
        String::from_utf8_lossy(&encoders_output.stderr)
    );
    let muxers_text = format!(
        "{}{}",
        String::from_utf8_lossy(&muxers_output.stdout),
        String::from_utf8_lossy(&muxers_output.stderr)
    );
    let encoders = parse_encoders(&encoders_text);
    let muxers = parse_muxers(&muxers_text);

    PRESET_CANDIDATES
        .iter()
        .filter_map(|preset| {
            if !muxers.iter().any(|muxer| muxer == preset.muxer) {
                return None;
            }
            let video = preset
                .video_encoders
                .iter()
                .find(|candidate| {
                    encoders
                        .iter()
                        .any(|encoder| encoder.as_str() == **candidate)
                })
                .copied();
            let audio = preset
                .audio_encoders
                .iter()
                .find(|candidate| {
                    encoders
                        .iter()
                        .any(|encoder| encoder.as_str() == **candidate)
                })
                .copied();
            if (preset.category == "video" && (video.is_none() || audio.is_none()))
                || (preset.category == "audio" && audio.is_none())
            {
                return None;
            }
            Some(ConversionPreset {
                key: preset.key,
                label: preset.label,
                category: preset.category,
                extension: preset.extension,
                muxer: preset.muxer,
                video_encoder: video,
                audio_encoder: audio,
                video_bitrate: preset.video_bitrate,
                audio_bitrate: preset.audio_bitrate,
            })
        })
        .collect()
}

fn parse_encoders(list: &str) -> Vec<String> {
    list.lines()
        .filter_map(|line| {
            let fields = line.split_whitespace().collect::<Vec<_>>();
            (fields.len() >= 2
                && fields[0].len() == 6
                && matches!(fields[0].chars().next(), Some('V' | 'A')))
            .then(|| fields[1].to_owned())
        })
        .collect()
}

fn parse_muxers(list: &str) -> Vec<String> {
    list.lines()
        .filter_map(|line| {
            let fields = line.split_whitespace().collect::<Vec<_>>();
            (fields.len() >= 2 && fields[0].contains('E')).then(|| fields[1].to_owned())
        })
        .collect()
}

pub fn run_download(
    url: String,
    folder: PathBuf,
    format: DownloadFormat,
    control: JobControl,
    sender: std::sync::mpsc::Sender<JobEvent>,
) {
    thread::spawn(move || {
        if control.cancelled.load(Ordering::SeqCst) {
            let _ = sender.send(JobEvent::Cancelled);
            return;
        }
        let mut command = Command::new("yt-dlp");
        command.args([
            "--newline",
            "--no-warnings",
            "--progress",
            "--progress-template",
            "download:%(progress._percent_str)s",
            "--no-playlist",
            "--paths",
        ]);
        command.arg(&folder);
        command.args(["--output", "%(title)s.%(ext)s"]);
        match format {
            DownloadFormat::Mp4 => {
                command.args([
                    "--format",
                    "bestvideo[ext=mp4]+bestaudio[ext=m4a]/best[ext=mp4]/best",
                ]);
            }
            DownloadFormat::M4a => {
                command.args([
                    "--format",
                    "bestaudio/best",
                    "--extract-audio",
                    "--audio-format",
                    "m4a",
                    "--audio-quality",
                    "0",
                ]);
            }
            DownloadFormat::Flac => {
                command.args([
                    "--format",
                    "bestaudio/best",
                    "--extract-audio",
                    "--audio-format",
                    "flac",
                    "--audio-quality",
                    "0",
                ]);
            }
        }
        command
            .arg(&url)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .stdin(Stdio::null());

        let mut process = match command.spawn() {
            Ok(process) => process,
            Err(error) => {
                let _ = sender.send(JobEvent::Failed(format!("Could not start yt-dlp: {error}")));
                return;
            }
        };
        let stdout = process.stdout.take();
        let stderr = process.stderr.take();
        if let Ok(mut active) = control.child.lock() {
            *active = Some(process);
        }
        let stderr_thread = stderr.map(|mut pipe| {
            thread::spawn(move || {
                let mut text = String::new();
                let _ = pipe.read_to_string(&mut text);
                text
            })
        });

        if let Some(stdout) = stdout {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if control.cancelled.load(Ordering::SeqCst) {
                    continue;
                }
                if let Some(percent) = parse_percent(&line) {
                    let _ = sender.send(JobEvent::Progress(
                        percent,
                        format!("Downloading {percent:.1}%"),
                    ));
                } else if !line.trim().is_empty() {
                    let _ = sender.send(JobEvent::Progress(0.0, line));
                }
            }
        }
        let status = if let Ok(mut active) = control.child.lock() {
            if let Some(child) = active.as_mut() {
                child.wait().ok()
            } else {
                None
            }
        } else {
            None
        };
        if let Ok(mut active) = control.child.lock() {
            *active = None;
        }
        let error_text = stderr_thread
            .and_then(|thread| thread.join().ok())
            .unwrap_or_default();
        if control.cancelled.load(Ordering::SeqCst) {
            let _ = sender.send(JobEvent::Cancelled);
        } else if status.is_some_and(|status| status.success()) {
            let _ = sender.send(JobEvent::Finished("Download complete".to_owned()));
        } else {
            let detail = error_text
                .lines()
                .rev()
                .find(|line| !line.trim().is_empty())
                .unwrap_or("The download failed.");
            let _ = sender.send(JobEvent::Failed(detail.to_owned()));
        }
    });
}

pub fn run_conversion(
    source: PathBuf,
    folder: PathBuf,
    preset: ConversionPreset,
    control: JobControl,
    sender: std::sync::mpsc::Sender<JobEvent>,
) {
    thread::spawn(move || {
        let ffprobe = Command::new("ffprobe")
            .args([
                "-v",
                "error",
                "-show_entries",
                "format=duration:stream=codec_type",
                "-of",
                "json",
            ])
            .arg(&source)
            .output();
        let Ok(probe) = ffprobe else {
            let _ = sender.send(JobEvent::Failed(
                "ffprobe is not available in this app.".to_owned(),
            ));
            return;
        };
        if !probe.status.success() {
            let _ = sender.send(JobEvent::Failed(
                "The selected source file could not be read.".to_owned(),
            ));
            return;
        }
        let parsed: Value = serde_json::from_slice(&probe.stdout).unwrap_or(Value::Null);
        let duration = parsed
            .get("format")
            .and_then(|v| v.get("duration"))
            .and_then(Value::as_str)
            .and_then(|v| v.parse::<f64>().ok());
        let has_video = parsed
            .get("streams")
            .and_then(Value::as_array)
            .is_some_and(|streams| {
                streams
                    .iter()
                    .any(|stream| stream.get("codec_type").and_then(Value::as_str) == Some("video"))
            });
        if preset.category == "video" && !has_video {
            let _ = sender.send(JobEvent::Failed(
                "The selected source does not contain a video stream.".to_owned(),
            ));
            return;
        }
        if control.cancelled.load(Ordering::SeqCst) {
            let _ = sender.send(JobEvent::Cancelled);
            return;
        }
        let output = unique_output_path(&source, &folder, &preset);
        let mut command = Command::new("ffmpeg");
        command
            .args([
                "-hide_banner",
                "-nostdin",
                "-n",
                "-v",
                "error",
                "-progress",
                "pipe:1",
                "-i",
            ])
            .arg(&source);
        if preset.category == "video" {
            command
                .args(["-map", "0:v:0?", "-map", "0:a:0?", "-c:v"])
                .arg(preset.video_encoder().unwrap_or("mpeg4"));
            if preset.video_bitrate.is_some() {
                command.args(["-b:v", preset.video_bitrate.unwrap()]);
            } else {
                command.args(["-q:v", "3"]);
            }
            if let Some(audio) = preset.audio_encoder() {
                command.args(["-c:a", audio]);
            }
        } else {
            command
                .args(["-map", "0:a:0?", "-vn", "-c:a"])
                .arg(preset.audio_encoder().unwrap_or("aac"));
        }
        if let Some(bitrate) = preset.audio_bitrate {
            command.args(["-b:a", bitrate]);
        }
        command
            .args(["-f", preset.muxer])
            .arg(&output)
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .stdin(Stdio::null());

        let mut process = match command.spawn() {
            Ok(process) => process,
            Err(error) => {
                let _ = sender.send(JobEvent::Failed(format!("Could not start FFmpeg: {error}")));
                return;
            }
        };
        let stdout = process.stdout.take();
        let stderr = process.stderr.take();
        if let Ok(mut active) = control.child.lock() {
            *active = Some(process);
        }
        let stderr_thread = stderr.map(|mut pipe| {
            thread::spawn(move || {
                let mut text = String::new();
                let _ = pipe.read_to_string(&mut text);
                text
            })
        });
        if let Some(stdout) = stdout {
            for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                if line.starts_with("out_time_us=") || line.starts_with("out_time_ms=") {
                    if let (Some(duration), Some(micros)) = (
                        duration,
                        line.split_once('=')
                            .and_then(|(_, value)| value.parse::<f64>().ok()),
                    ) {
                        let percent = (micros / (duration * 1_000_000.0) * 100.0).clamp(0.0, 100.0);
                        let _ = sender.send(JobEvent::Progress(
                            percent,
                            format!("Converting {percent:.1}%"),
                        ));
                    }
                }
            }
        }
        let status = if let Ok(mut active) = control.child.lock() {
            if let Some(child) = active.as_mut() {
                child.wait().ok()
            } else {
                None
            }
        } else {
            None
        };
        if let Ok(mut active) = control.child.lock() {
            *active = None;
        }
        let error_text = stderr_thread
            .and_then(|thread| thread.join().ok())
            .unwrap_or_default();
        if control.cancelled.load(Ordering::SeqCst) {
            let _ = fs::remove_file(&output);
            let _ = sender.send(JobEvent::Cancelled);
        } else if status.is_some_and(|status| status.success()) {
            let _ = sender.send(JobEvent::Finished(format!("Saved: {}", output.display())));
        } else {
            let _ = fs::remove_file(&output);
            let detail = error_text
                .lines()
                .rev()
                .find(|line| !line.trim().is_empty())
                .unwrap_or("The conversion failed.");
            let _ = sender.send(JobEvent::Failed(detail.to_owned()));
        }
    });
}

fn parse_percent(line: &str) -> Option<f64> {
    let percent_at = line.find('%')?;
    let before = line[..percent_at].trim_end();
    let start = before
        .rfind(|c: char| !(c.is_ascii_digit() || c == '.'))
        .map_or(0, |i| i + 1);
    before[start..]
        .parse::<f64>()
        .ok()
        .map(|v| v.clamp(0.0, 100.0))
}

fn unique_output_path(source: &Path, folder: &Path, preset: &ConversionPreset) -> PathBuf {
    let stem = source
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("converted");
    let mut candidate = folder.join(format!("{stem}{}", preset.extension));
    let mut suffix = 1;
    while candidate.exists() {
        candidate = folder.join(format!("{stem} ({suffix}){}", preset.extension));
        suffix += 1;
    }
    candidate
}

#[cfg(test)]
mod tests {
    use super::{
        discover_conversion_presets_with, parse_percent, unique_output_path, validate_http_url,
        ConversionPreset,
    };
    use std::path::Path;

    #[test]
    fn accepts_http_links_and_rejects_other_schemes() {
        assert_eq!(
            validate_http_url(" https://example.com/video ").unwrap(),
            "https://example.com/video"
        );
        assert!(validate_http_url("file:///tmp/a").is_err());
        assert!(validate_http_url("https://example.com/\n--exec").is_err());
    }

    #[test]
    fn reads_percent_progress() {
        assert_eq!(parse_percent("download:  7.2%"), Some(7.2));
        assert_eq!(parse_percent("download: done"), None);
    }

    #[test]
    fn detects_formats_from_the_bundled_ffmpeg() {
        if std::path::Path::new("/app/bin/ffmpeg").is_file() {
            let presets = discover_conversion_presets_with("/app/bin/ffmpeg");
            assert!(presets.iter().any(|preset| preset.key == "mp4"));
            assert!(presets.iter().any(|preset| preset.key == "m4a"));
            assert!(presets.iter().any(|preset| preset.key == "flac"));
        }
    }

    #[test]
    fn does_not_overwrite_existing_converted_files() {
        let root = std::env::temp_dir().join(format!("geng-ultimate-test-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&root);
        let source = Path::new("song.wav");
        let preset = ConversionPreset {
            key: "mp3",
            label: "MP3",
            category: "audio",
            extension: ".mp3",
            muxer: "mp3",
            video_encoder: None,
            audio_encoder: Some("libmp3lame"),
            video_bitrate: None,
            audio_bitrate: None,
        };
        let first = root.join("song.mp3");
        let _ = std::fs::write(&first, b"occupied");
        assert_eq!(
            unique_output_path(source, &root, &preset)
                .file_name()
                .unwrap(),
            "song (1).mp3"
        );
        let _ = std::fs::remove_dir_all(root);
    }

    #[test]
    fn appends_each_url_to_the_requested_history_path() {
        let root =
            std::env::temp_dir().join(format!("geng-ultimate-history-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let original_home = std::env::var_os("HOME");
        std::env::set_var("HOME", &root);

        let path = super::append_url_history("https://example.com/video").unwrap();
        assert_eq!(
            path,
            root.join("Geng-Ultimate").join("URL_Link").join("URL.txt")
        );
        assert_eq!(
            std::fs::read_to_string(&path).unwrap(),
            "https://example.com/video\n"
        );

        match original_home {
            Some(home) => std::env::set_var("HOME", home),
            None => std::env::remove_var("HOME"),
        }
        let _ = std::fs::remove_dir_all(root);
    }
}

use crate::jobs::{JobControl, JobEvent};
use crate::linux;
use serde_json::Value;
use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Output, Stdio};
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

pub const SURFACE_BLOCK_BYTES: u64 = 4096;
pub const MAX_RECOVERY_SEARCH_RESULTS: usize = 500;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecoverySearchResults {
    pub files: Vec<PathBuf>,
    pub truncated: bool,
}

#[derive(Clone, Debug)]
pub struct BlockDevice {
    pub path: String,
    pub kernel_name: String,
    pub parent: Option<String>,
    pub kind: String,
    pub size_bytes: u64,
    pub model: String,
    pub serial: String,
    pub transport: String,
    pub rotational: Option<bool>,
    pub filesystem: String,
    pub partition_table: String,
    pub mountpoints: Vec<String>,
}

impl BlockDevice {
    pub fn is_selectable(&self) -> bool {
        matches!(self.kind.as_str(), "disk" | "part")
    }

    pub fn media_kind(&self) -> &'static str {
        if self.transport.eq_ignore_ascii_case("nvme") {
            "NVMe SSD"
        } else if self.rotational == Some(true) {
            "HDD"
        } else if self.rotational == Some(false) {
            "SSD"
        } else {
            "Unknown"
        }
    }

    pub fn is_mounted(&self) -> bool {
        self.mountpoints.iter().any(|mount| !mount.is_empty())
    }
}

#[derive(Clone, Debug, Default)]
pub struct SmartReport {
    pub health_passed: Option<bool>,
    pub temperature_c: Option<i64>,
    pub power_on_hours: Option<u64>,
    pub power_cycles: Option<u64>,
    pub model: String,
    pub serial: String,
    pub firmware: String,
    pub reallocated_sectors: Option<u64>,
    pub pending_sectors: Option<u64>,
    pub uncorrectable_sectors: Option<u64>,
    pub media_errors: Option<u64>,
}

#[derive(Clone, Debug)]
pub enum SurfaceEvent {
    Progress(f64),
    BadBlock(u64),
    Finished(u64),
    Failed(String),
    Cancelled,
}

enum ScanOutput {
    BadBlock(String),
    ProgressLine(String),
}

pub fn list_block_devices() -> Result<Vec<BlockDevice>, String> {
    let args = [
        "--json",
        "--bytes",
        "--paths",
        "--output",
        "NAME,KNAME,PKNAME,TYPE,SIZE,MODEL,SERIAL,TRAN,ROTA,FSTYPE,MOUNTPOINTS,PTTYPE",
    ];
    let output = linux::run_host_program("lsblk", &args)?;
    if !output.status.success() {
        let fallback = linux::run_host_program(
            "lsblk",
            &[
                "--json",
                "--bytes",
                "--paths",
                "--output",
                "NAME,KNAME,PKNAME,TYPE,SIZE,MODEL,SERIAL,TRAN,ROTA,FSTYPE,MOUNTPOINT,PTTYPE",
            ],
        )?;
        if !fallback.status.success() {
            return Err(command_error(&fallback));
        }
        return parse_lsblk(&fallback.stdout);
    }
    parse_lsblk(&output.stdout)
}

fn parse_lsblk(output: &[u8]) -> Result<Vec<BlockDevice>, String> {
    let value: Value = serde_json::from_slice(output)
        .map_err(|error| format!("Could not read the block-device list: {error}"))?;
    let mut devices = Vec::new();
    if let Some(nodes) = value.get("blockdevices").and_then(Value::as_array) {
        for node in nodes {
            collect_devices(node, None, &mut devices);
        }
    }
    devices.retain(|device| !matches!(device.kind.as_str(), "loop" | "rom" | "ram"));
    devices.sort_by(|left, right| {
        left.path
            .cmp(&right.path)
            .then_with(|| left.kind.cmp(&right.kind))
    });
    if devices.iter().any(BlockDevice::is_selectable) {
        Ok(devices)
    } else {
        Err("Linux did not report any HDD/SSD devices.".to_owned())
    }
}

fn collect_devices(node: &Value, inherited_parent: Option<&str>, output: &mut Vec<BlockDevice>) {
    let path = json_string(node, "path")
        .or_else(|| json_string(node, "name"))
        .unwrap_or_default();
    let kernel_name = json_string(node, "kname")
        .or_else(|| path.rsplit('/').next().map(str::to_owned))
        .unwrap_or_default();
    let parent = json_string(node, "pkname").or_else(|| inherited_parent.map(str::to_owned));
    let kind = json_string(node, "type").unwrap_or_default();
    if !path.is_empty() && !kind.is_empty() {
        output.push(BlockDevice {
            path,
            kernel_name: kernel_name.clone(),
            parent,
            kind,
            size_bytes: json_u64(node.get("size")),
            model: json_string(node, "model").unwrap_or_default(),
            serial: json_string(node, "serial").unwrap_or_default(),
            transport: json_string(node, "tran").unwrap_or_default(),
            rotational: node
                .get("rota")
                .and_then(Value::as_u64)
                .map(|value| value != 0),
            filesystem: json_string(node, "fstype").unwrap_or_default(),
            partition_table: json_string(node, "pttype").unwrap_or_default(),
            mountpoints: json_string_list(node.get("mountpoints"))
                .or_else(|| json_string_list(node.get("mountpoint")))
                .unwrap_or_default(),
        });
    }
    if let Some(children) = node.get("children").and_then(Value::as_array) {
        for child in children {
            collect_devices(child, Some(&kernel_name), output);
        }
    }
}

fn json_string(node: &Value, key: &str) -> Option<String> {
    node.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
}

fn json_u64(value: Option<&Value>) -> u64 {
    value
        .and_then(|value| {
            value
                .as_u64()
                .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
        })
        .unwrap_or_default()
}

fn json_string_list(value: Option<&Value>) -> Option<Vec<String>> {
    let value = value?;
    if let Some(values) = value.as_array() {
        return Some(
            values
                .iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect(),
        );
    }
    value.as_str().map(|value| vec![value.to_owned()])
}

pub fn has_mounted_volume(device: &BlockDevice, devices: &[BlockDevice]) -> bool {
    let root = physical_root(device, devices);
    devices.iter().any(|candidate| {
        if !candidate.is_mounted() {
            return false;
        }
        if device.kind == "disk" {
            physical_root(candidate, devices) == root
        } else {
            is_in_device_tree(candidate, device, devices)
        }
    })
}

fn is_in_device_tree(
    candidate: &BlockDevice,
    ancestor: &BlockDevice,
    devices: &[BlockDevice],
) -> bool {
    if candidate.path == ancestor.path || candidate.kernel_name == ancestor.kernel_name {
        return true;
    }
    let mut current = candidate;
    let mut remaining = devices.len();
    while remaining > 0 {
        remaining -= 1;
        let Some(parent_name) = current.parent.as_deref() else {
            return false;
        };
        let parent_name = parent_name.rsplit('/').next().unwrap_or(parent_name);
        if parent_name == ancestor.kernel_name {
            return true;
        }
        let Some(parent) = devices
            .iter()
            .find(|device| device.kernel_name == parent_name)
        else {
            return false;
        };
        current = parent;
    }
    false
}

fn physical_root<'a>(device: &'a BlockDevice, devices: &'a [BlockDevice]) -> &'a str {
    let mut current = device;
    let mut remaining = devices.len();
    while current.kind != "disk" && remaining > 0 {
        remaining -= 1;
        let Some(parent_name) = current.parent.as_deref() else {
            break;
        };
        let parent_name = parent_name.rsplit('/').next().unwrap_or(parent_name);
        let Some(parent) = devices
            .iter()
            .find(|candidate| candidate.kernel_name == parent_name)
        else {
            break;
        };
        current = parent;
    }
    &current.kernel_name
}

pub fn physical_disk(device: &BlockDevice, devices: &[BlockDevice]) -> BlockDevice {
    let root = physical_root(device, devices);
    devices
        .iter()
        .find(|candidate| candidate.kind == "disk" && candidate.kernel_name == root)
        .cloned()
        .unwrap_or_else(|| device.clone())
}

pub fn destination_is_source_disk(
    device: &BlockDevice,
    destination: &Path,
    devices: &[BlockDevice],
) -> Result<bool, String> {
    let destination = destination.to_string_lossy();
    let output = linux::run_host_program(
        "findmnt",
        &[
            "--noheadings",
            "--output",
            "SOURCE",
            "--target",
            &destination,
        ],
    )?;
    if !output.status.success() {
        return Err(command_error(&output));
    }
    let output_text = String::from_utf8_lossy(&output.stdout);
    let source = output_text
        .trim()
        .split('[')
        .next()
        .unwrap_or_default()
        .trim();
    if source.is_empty() {
        return Err("Could not determine which drive holds the destination folder.".to_owned());
    }
    if !source.starts_with("/dev/")
        && !source.starts_with("UUID=")
        && !source.starts_with("PARTUUID=")
    {
        return Err(
            "Could not map the destination filesystem to a drive. Choose a mounted folder on another drive."
                .to_owned(),
        );
    }
    let mut sources = Vec::new();
    for item in source.split(',') {
        let item = item.trim();
        let item = item.split('[').next().unwrap_or(item).trim();
        let resolved = if item.starts_with("/dev/") {
            item.to_owned()
        } else {
            let output = linux::run_host_program("findfs", &[item])?;
            if !output.status.success() {
                continue;
            }
            String::from_utf8_lossy(&output.stdout).trim().to_owned()
        };
        if !resolved.is_empty() {
            sources.push(resolved);
        }
    }
    if sources.is_empty() {
        return Err("Could not map the destination filesystem to a drive.".to_owned());
    }
    let selected_root = physical_root(device, devices);
    let mut every_source_mapped = true;
    for source in sources {
        let canonical_source = canonical_device_path(&source);
        let mut source_mapped = false;
        for candidate in devices {
            if candidate.path == source
                || format!("/dev/{}", candidate.kernel_name) == source
                || canonical_device_path(&candidate.path) == canonical_source
            {
                source_mapped = true;
                if physical_root(candidate, devices) == selected_root {
                    return Ok(true);
                }
            }
        }
        every_source_mapped &= source_mapped;
    }
    if !every_source_mapped {
        return Err("Could not map the destination filesystem to a drive.".to_owned());
    }
    Ok(false)
}

fn canonical_device_path(path: &str) -> String {
    let Ok(output) = linux::run_host_program("readlink", &["-f", path]) else {
        return path.to_owned();
    };
    if output.status.success() {
        let resolved = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        if !resolved.is_empty() {
            return resolved;
        }
    }
    path.to_owned()
}

pub fn read_smart_report(device_path: &str, transport: &str) -> Result<SmartReport, String> {
    let smartctl = linux::resolve_host_executable(&["smartctl"])?;
    let output = smartctl_with_usb_fallback(&smartctl, &["-a", "-j"], device_path, transport)?;
    let stdout = String::from_utf8_lossy(&output.stdout);
    let json_start = stdout.find('{').ok_or_else(|| {
        if output.status.success() {
            "smartctl did not return SMART data for this device.".to_owned()
        } else {
            command_error(&output)
        }
    })?;
    let value: Value = serde_json::from_str(&stdout[json_start..])
        .map_err(|error| format!("Could not read SMART data: {error}"))?;

    let health_passed = value
        .pointer("/smart_status/passed")
        .and_then(Value::as_bool);
    let temperature_c = value
        .pointer("/temperature/current")
        .and_then(value_i64)
        .or_else(|| {
            value
                .pointer("/nvme_smart_health_information_log/temperature")
                .and_then(value_i64)
        })
        .map(|temperature| {
            if (200..500).contains(&temperature) {
                temperature - 273
            } else {
                temperature
            }
        });
    let power_on_hours = value
        .pointer("/power_on_time/hours")
        .and_then(value_u64)
        .or_else(|| {
            value
                .pointer("/nvme_smart_health_information_log/power_on_hours")
                .and_then(value_u64)
        });
    let power_cycles = value
        .pointer("/power_cycle_count/count")
        .and_then(value_u64)
        .or_else(|| {
            value
                .pointer("/nvme_smart_health_information_log/power_cycles")
                .and_then(value_u64)
        });

    if !output.status.success()
        && health_passed.is_none()
        && temperature_c.is_none()
        && power_on_hours.is_none()
        && power_cycles.is_none()
    {
        return Err(command_error(&output));
    }

    Ok(SmartReport {
        health_passed,
        temperature_c,
        power_on_hours,
        power_cycles,
        model: json_string(&value, "model_name").unwrap_or_default(),
        serial: json_string(&value, "serial_number").unwrap_or_default(),
        firmware: json_string(&value, "firmware_version").unwrap_or_default(),
        reallocated_sectors: ata_attribute(&value, &["Reallocated_Sector_Ct"]),
        pending_sectors: ata_attribute(&value, &["Current_Pending_Sector"]),
        uncorrectable_sectors: ata_attribute(&value, &["Offline_Uncorrectable"]),
        media_errors: value
            .pointer("/nvme_smart_health_information_log/media_errors")
            .and_then(value_u64),
    })
}

fn ata_attribute(value: &Value, names: &[&str]) -> Option<u64> {
    value
        .pointer("/ata_smart_attributes/table")
        .and_then(Value::as_array)?
        .iter()
        .find(|attribute| {
            attribute
                .get("name")
                .and_then(Value::as_str)
                .is_some_and(|name| names.contains(&name))
        })?
        .pointer("/raw/value")
        .and_then(value_u64)
}

fn value_u64(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
}

fn value_i64(value: &Value) -> Option<i64> {
    value
        .as_i64()
        .or_else(|| value.as_str().and_then(|text| text.parse().ok()))
}

pub fn run_smart_short_test(device_path: &str, transport: &str) -> Result<String, String> {
    let smartctl = linux::resolve_host_executable(&["smartctl"])?;
    let output = smartctl_with_usb_fallback(&smartctl, &["-t", "short"], device_path, transport)?;
    if output.status.success() {
        let message = String::from_utf8_lossy(&output.stdout).trim().to_owned();
        Ok(if message.is_empty() {
            "SMART short test started.".to_owned()
        } else {
            message
        })
    } else {
        Err(command_error(&output))
    }
}

fn smartctl_with_usb_fallback(
    smartctl: &str,
    operation_args: &[&str],
    device_path: &str,
    transport: &str,
) -> Result<Output, String> {
    let mut args = operation_args.to_vec();
    args.push(device_path);
    let first = linux::run_privileged_output(smartctl, &args)?;
    if first.status.success() || !transport.eq_ignore_ascii_case("usb") {
        return Ok(first);
    }

    let mut best_error = first;
    for device_type in ["sat", "sat,12", "sat,16"] {
        let mut args = operation_args.to_vec();
        args.extend(["-d", device_type, device_path]);
        let output = linux::run_privileged_output(smartctl, &args)?;
        if output.status.success() || smartctl_output_has_health_data(&output) {
            return Ok(output);
        }
        // Keep the last useful diagnostic so unsupported bridges report what
        // smartctl actually found instead of a generic failure.
        if !output.stderr.is_empty() || !output.stdout.is_empty() {
            best_error = output;
        }
    }
    Ok(best_error)
}

fn smartctl_output_has_health_data(output: &Output) -> bool {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let Some(json_start) = stdout.find('{') else {
        return false;
    };
    let Ok(value) = serde_json::from_str::<Value>(&stdout[json_start..]) else {
        return false;
    };
    value.pointer("/smart_status/passed").is_some()
        || value.pointer("/temperature/current").is_some()
        || value.pointer("/power_on_time/hours").is_some()
        || value.pointer("/ata_smart_attributes/table").is_some()
        || value
            .pointer("/nvme_smart_health_information_log")
            .is_some()
}

pub fn start_surface_scan(
    device: BlockDevice,
    devices: Vec<BlockDevice>,
    control: JobControl,
    sender: Sender<SurfaceEvent>,
) {
    thread::spawn(move || {
        if has_mounted_volume(&device, &devices) {
            let _ = sender.send(SurfaceEvent::Failed(
                "Unmount this drive and its partitions before starting a surface scan.".to_owned(),
            ));
            return;
        }
        let result = linux::resolve_host_executable(&["badblocks"]);
        let executable = match result {
            Ok(path) => path,
            Err(error) => {
                let _ = sender.send(SurfaceEvent::Failed(error));
                return;
            }
        };
        let block_size = SURFACE_BLOCK_BYTES.to_string();
        let args = [
            "-s",
            "-b",
            block_size.as_str(),
            "-c",
            "1024",
            device.path.as_str(),
        ];
        let mut command = match linux::privileged_command(&executable, &args) {
            Ok(command) => command,
            Err(error) => {
                let _ = sender.send(SurfaceEvent::Failed(error));
                return;
            }
        };
        command
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = match command.spawn() {
            Ok(child) => child,
            Err(error) => {
                let _ = sender.send(SurfaceEvent::Failed(format!(
                    "Could not start the read-only scanner: {error}"
                )));
                return;
            }
        };
        let stdout = child.stdout.take();
        let stderr = child.stderr.take();
        if let Ok(mut slot) = control.child.lock() {
            *slot = Some(child);
        }
        let (output_sender, output_receiver) = mpsc::channel();
        let stdout_thread = stdout.map(|stdout| {
            let output_sender = output_sender.clone();
            thread::spawn(move || {
                for line in BufReader::new(stdout).lines().map_while(Result::ok) {
                    let _ = output_sender.send(ScanOutput::BadBlock(line));
                }
            })
        });
        let stderr_thread = stderr.map(|stderr| {
            let output_sender = output_sender.clone();
            thread::spawn(move || read_progress_stream(stderr, output_sender))
        });
        drop(output_sender);
        let _ = sender.send(SurfaceEvent::Progress(0.0));
        let mut bad_blocks = 0u64;
        let mut latest_error = String::new();
        let exit_status = loop {
            while let Ok(record) = output_receiver.try_recv() {
                match record {
                    ScanOutput::BadBlock(line) => {
                        if let Ok(block) = line.trim().parse::<u64>() {
                            bad_blocks += 1;
                            let _ = sender.send(SurfaceEvent::BadBlock(block));
                        }
                    }
                    ScanOutput::ProgressLine(line) => {
                        if let Some(percent) = parse_scan_percent(&line) {
                            let _ = sender.send(SurfaceEvent::Progress(percent));
                        } else if !line.trim().is_empty() {
                            latest_error = line;
                        }
                    }
                }
            }
            let status = control.child.lock().ok().and_then(|mut slot| {
                slot.as_mut()
                    .and_then(|child| child.try_wait().ok().flatten())
            });
            if let Some(status) = status {
                if let Ok(mut slot) = control.child.lock() {
                    *slot = None;
                }
                break status;
            }
            thread::sleep(Duration::from_millis(100));
        };
        if let Some(thread) = stdout_thread {
            let _ = thread.join();
        }
        if let Some(thread) = stderr_thread {
            let _ = thread.join();
        }
        while let Ok(record) = output_receiver.try_recv() {
            if let ScanOutput::BadBlock(line) = record {
                if let Ok(block) = line.trim().parse::<u64>() {
                    bad_blocks += 1;
                    let _ = sender.send(SurfaceEvent::BadBlock(block));
                }
            }
        }
        if control.cancelled.load(Ordering::SeqCst) {
            let _ = sender.send(SurfaceEvent::Cancelled);
        } else if exit_status.success() {
            let _ = sender.send(SurfaceEvent::Finished(bad_blocks));
        } else {
            let _ = sender.send(SurfaceEvent::Failed(if latest_error.is_empty() {
                format!("The read-only scan exited with {exit_status}.")
            } else {
                latest_error
            }));
        }
    });
}

fn read_progress_stream(mut stream: impl Read, sender: Sender<ScanOutput>) {
    let mut buffer = [0u8; 256];
    let mut line = Vec::new();
    loop {
        let read = match stream.read(&mut buffer) {
            Ok(0) | Err(_) => break,
            Ok(read) => read,
        };
        for byte in buffer[..read].iter().copied() {
            if byte == b'\r' || byte == b'\n' {
                if !line.is_empty() {
                    let text = String::from_utf8_lossy(&line).trim().to_owned();
                    let _ = sender.send(ScanOutput::ProgressLine(text));
                    line.clear();
                }
            } else if line.len() < 4096 {
                line.push(byte);
            }
        }
    }
    if !line.is_empty() {
        let text = String::from_utf8_lossy(&line).trim().to_owned();
        let _ = sender.send(ScanOutput::ProgressLine(text));
    }
}

fn parse_scan_percent(line: &str) -> Option<f64> {
    let before_percent = line.split('%').next()?;
    before_percent
        .split_whitespace()
        .last()?
        .parse::<f64>()
        .ok()
        .map(|percent| percent.clamp(0.0, 100.0))
}

pub fn start_file_recovery(
    device: BlockDevice,
    destination: PathBuf,
    file_extensions: Vec<String>,
    control: JobControl,
    sender: Sender<JobEvent>,
) {
    thread::spawn(move || {
        let result = (|| {
            let photorec = linux::resolve_host_executable(&["photorec"])?;
            let chown = linux::resolve_host_executable(&["chown"])?;
            let output_base = recovery_output_base(&destination)?;
            let output_path = PathBuf::from(format!("{}.1", output_base.display()));
            let file_extensions = parse_file_extensions(&file_extensions.join(","))?;
            let mode = photorec_recovery_mode(&device, &file_extensions);
            // Run PhotoRec and restore ownership of its output in the same privileged
            // process. Otherwise recovered files are left owned by root and difficult
            // for the user to manage. The shell receives every path as a separate
            // argument; none of the selected paths are interpolated into the script.
            const RECOVERY_SCRIPT: &str = r#"
set -u
photorec=$1
output_base=$2
device=$3
mode=$4
owner_reference=$5
chown=$6
child=
stop_child() {
  if [ -n "$child" ]; then
    kill "$child" 2>/dev/null || :
    wait "$child" 2>/dev/null || :
  fi
  exit 143
}
trap stop_child HUP INT TERM
"$photorec" /d "$output_base" /cmd "$device" "$mode" &
child=$!
wait "$child"
status=$?
child=
if [ -d "${output_base}.1" ]; then
  "$chown" --recursive "--reference=$owner_reference" -- "${output_base}.1" || {
    if [ "$status" -eq 0 ]; then exit 125; fi
  }
fi
exit "$status"
"#;
            let output_base = output_base.to_string_lossy().into_owned();
            let owner_reference = destination.to_string_lossy().into_owned();
            let args = [
                "-c",
                RECOVERY_SCRIPT,
                "geng-ultimate-recovery",
                photorec.as_str(),
                output_base.as_str(),
                device.path.as_str(),
                mode.as_str(),
                owner_reference.as_str(),
                chown.as_str(),
            ];
            let mut command = linux::privileged_command("/bin/sh", &args)?;
            command
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::piped());
            let mut child = command
                .spawn()
                .map_err(|error| format!("Could not start PhotoRec: {error}"))?;
            let stderr = child.stderr.take();
            let stderr_thread = stderr.map(|mut stderr| {
                thread::spawn(move || {
                    let mut output = String::new();
                    let _ = stderr.read_to_string(&mut output);
                    output
                })
            });
            if let Ok(mut slot) = control.child.lock() {
                *slot = Some(child);
            }
            let _ = sender.send(JobEvent::Progress(
                0.0,
                "Waiting for administrator authorization or PhotoRec to start.".to_owned(),
            ));
            let exit_status = loop {
                if let Some(status) = control.child.lock().ok().and_then(|mut slot| {
                    slot.as_mut()
                        .and_then(|child| child.try_wait().ok().flatten())
                }) {
                    if let Ok(mut slot) = control.child.lock() {
                        *slot = None;
                    }
                    break status;
                }
                if control.cancelled.load(Ordering::SeqCst) {
                    if let Ok(mut slot) = control.child.lock() {
                        if let Some(child) = slot.as_mut() {
                            let _ = child.kill();
                        }
                    }
                }
                thread::sleep(Duration::from_millis(700));
            };
            let diagnostic = stderr_thread
                .and_then(|thread| thread.join().ok())
                .unwrap_or_default();
            if control.cancelled.load(Ordering::SeqCst) {
                let _ = sender.send(JobEvent::Cancelled);
            } else if exit_status.success() {
                let _ = sender.send(JobEvent::Finished(output_path.display().to_string()));
            } else {
                let detail = diagnostic
                    .lines()
                    .rev()
                    .find(|line| !line.trim().is_empty());
                let message = match detail {
                    Some(detail) => format!("{detail} (PhotoRec exited with {exit_status}.)"),
                    None => match exit_status.code() {
                        Some(126) => "Administrator authentication was canceled or denied."
                            .to_owned(),
                        Some(127) => "The administrator command could not start. Check that a polkit authentication agent is running.".to_owned(),
                        _ => format!(
                            "PhotoRec exited with {exit_status}. Check the selected source and destination."
                        ),
                    },
                };
                let _ = sender.send(JobEvent::Failed(message));
            }
            Ok::<(), String>(())
        })();
        if let Err(error) = result {
            let _ = sender.send(JobEvent::Failed(error));
        }
    });
}

pub fn parse_file_extensions(input: &str) -> Result<Vec<String>, String> {
    let mut extensions = Vec::new();
    for value in input
        .split(|character: char| character == ',' || character == ';' || character.is_whitespace())
    {
        let value = value.trim().trim_start_matches('.').to_ascii_lowercase();
        if value.is_empty() {
            continue;
        }
        if !value
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'+'))
        {
            return Err(format!(
                "Invalid file extension '{value}'. Use letters and numbers, separated by commas."
            ));
        }
        if !extensions.contains(&value) {
            extensions.push(value);
        }
        if extensions.len() > 32 {
            return Err("Choose no more than 32 file extensions at a time.".to_owned());
        }
    }
    Ok(extensions)
}

fn photorec_recovery_mode(device: &BlockDevice, extensions: &[String]) -> String {
    let mut commands = Vec::new();
    if device.kind == "part" {
        commands.push("partition_none".to_owned());
    }
    commands.push("fileopt".to_owned());
    if extensions.is_empty() {
        commands.push("everything,enable".to_owned());
    } else {
        commands.push("everything,disable".to_owned());
        for extension in extensions {
            commands.push(format!("{extension},enable"));
        }
    }
    commands.extend(["freespace".to_owned(), "search".to_owned()]);
    commands.join(",")
}

pub fn search_recovered_files(
    root: &Path,
    name_prefix: &str,
    extensions: &[String],
    limit: usize,
) -> Result<RecoverySearchResults, String> {
    if !root.is_dir() {
        return Err("Choose an existing destination folder first.".to_owned());
    }

    let prefix = name_prefix.trim().to_lowercase();
    let extension_filter = extensions
        .iter()
        .map(|extension| extension.trim_start_matches('.').to_lowercase())
        .filter(|extension| !extension.is_empty())
        .collect::<Vec<_>>();
    let result_limit = limit.max(1);
    let mut pending = vec![root.to_path_buf()];
    let mut files = Vec::new();
    let mut truncated = false;

    'walk: while let Some(directory) = pending.pop() {
        let entries = fs::read_dir(&directory)
            .map_err(|error| format!("Could not search {}: {error}", directory.display()))?;
        for entry in entries {
            let entry =
                entry.map_err(|error| format!("Could not read a destination entry: {error}"))?;
            let file_type = entry.file_type().map_err(|error| {
                format!("Could not inspect {}: {error}", entry.path().display())
            })?;
            if file_type.is_dir() {
                pending.push(entry.path());
                continue;
            }
            if !file_type.is_file() {
                continue;
            }

            let path = entry.path();
            let file_name = path
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .to_lowercase();
            if !prefix.is_empty() && !file_name.starts_with(&prefix) {
                continue;
            }
            if !extension_filter.is_empty() {
                let extension = path
                    .extension()
                    .map(|value| value.to_string_lossy().to_lowercase());
                if !extension.is_some_and(|extension| extension_filter.contains(&extension)) {
                    continue;
                }
            }

            if files.len() == result_limit {
                truncated = true;
                break 'walk;
            }
            files.push(path);
        }
    }

    files.sort_by(|left, right| left.file_name().cmp(&right.file_name()));
    Ok(RecoverySearchResults { files, truncated })
}

fn recovery_output_base(destination: &Path) -> Result<PathBuf, String> {
    if !destination.is_dir() {
        return Err("Choose an existing destination folder.".to_owned());
    }
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let mut suffix = stamp;
    loop {
        let candidate = destination.join(format!("Geng-Ultimate-Recovered-{suffix}"));
        let generated = PathBuf::from(format!("{}.1", candidate.display()));
        if !candidate.exists() && !generated.exists() {
            return Ok(candidate);
        }
        suffix = suffix.saturating_add(1);
    }
}

fn command_error(output: &Output) -> String {
    linux::command_failure(output)
}

pub fn format_capacity(bytes: u64) -> String {
    if bytes >= 1_000_000_000_000 {
        format!("{:.2} TB", bytes as f64 / 1_000_000_000_000.0)
    } else if bytes >= 1_000_000_000 {
        format!("{:.1} GB", bytes as f64 / 1_000_000_000.0)
    } else if bytes >= 1_000_000 {
        format!("{:.0} MB", bytes as f64 / 1_000_000.0)
    } else {
        format!("{bytes} B")
    }
}

#[cfg(test)]
mod tests {
    use super::{
        has_mounted_volume, parse_file_extensions, parse_scan_percent, photorec_recovery_mode,
        search_recovered_files, smartctl_output_has_health_data, BlockDevice,
    };
    use std::fs;
    use std::os::unix::process::ExitStatusExt;
    use std::path::PathBuf;
    use std::process::Output;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn smartctl_output(status: i32, json: &str) -> Output {
        Output {
            status: std::process::ExitStatus::from_raw(status << 8),
            stdout: json.as_bytes().to_vec(),
            stderr: Vec::new(),
        }
    }

    #[test]
    fn smart_report_with_health_data_is_accepted_with_smartctl_status_bits() {
        let output = smartctl_output(
            64,
            r#"{"smart_status":{"passed":true},"temperature":{"current":35}}"#,
        );
        assert!(smartctl_output_has_health_data(&output));
    }

    #[test]
    fn smart_report_without_health_data_is_not_accepted() {
        let output = smartctl_output(1, r#"{"json_format_version":[1,0]}"#);
        assert!(!smartctl_output_has_health_data(&output));
    }

    #[test]
    fn surface_scan_progress_parses_fractional_percentages() {
        assert_eq!(parse_scan_percent("0.03% done, 0:01 elapsed"), Some(0.03));
    }

    #[test]
    fn file_extension_filters_are_normalized_and_safe() {
        assert_eq!(
            parse_file_extensions("JPG, .pdf; png jpg").unwrap(),
            vec!["jpg", "pdf", "png"]
        );
        assert!(parse_file_extensions("jpg,../tmp").is_err());
    }

    #[test]
    fn photorec_mode_limits_recovery_to_selected_extensions() {
        let device = block("/dev/sda", "sda", None, "disk", false);
        assert_eq!(
            photorec_recovery_mode(&device, &["jpg".to_owned(), "pdf".to_owned()]),
            "fileopt,everything,disable,jpg,enable,pdf,enable,freespace,search"
        );
    }

    #[test]
    fn recovery_search_matches_name_prefix_and_extension_recursively() {
        let root = temporary_recovery_directory();
        fs::create_dir_all(root.join("recup_dir.1/nested")).unwrap();
        fs::write(root.join("recup_dir.1/Photo_01.JPG"), b"jpg").unwrap();
        fs::write(root.join("recup_dir.1/Photo_02.pdf"), b"pdf").unwrap();
        fs::write(root.join("recup_dir.1/nested/Photo_03.jpg"), b"jpg").unwrap();
        fs::write(root.join("recup_dir.1/Other.jpg"), b"jpg").unwrap();

        let results = search_recovered_files(
            &root,
            "photo",
            &["jpg".to_owned()],
            super::MAX_RECOVERY_SEARCH_RESULTS,
        )
        .unwrap();
        assert_eq!(results.files.len(), 2);
        assert!(results.files.iter().all(|path| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .to_lowercase()
                .starts_with("photo")
        }));
        assert!(!results.truncated);
        fs::remove_dir_all(root).unwrap();
    }

    fn temporary_recovery_directory() -> PathBuf {
        let timestamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        std::env::temp_dir().join(format!(
            "geng-ultimate-recovery-search-{}-{timestamp}",
            std::process::id()
        ))
    }

    fn block(
        path: &str,
        kernel_name: &str,
        parent: Option<&str>,
        kind: &str,
        mounted: bool,
    ) -> BlockDevice {
        BlockDevice {
            path: path.to_owned(),
            kernel_name: kernel_name.to_owned(),
            parent: parent.map(str::to_owned),
            kind: kind.to_owned(),
            size_bytes: 1_000_000,
            model: String::new(),
            serial: String::new(),
            transport: String::new(),
            rotational: None,
            filesystem: String::new(),
            partition_table: String::new(),
            mountpoints: if mounted {
                vec!["/mnt/test".to_owned()]
            } else {
                Vec::new()
            },
        }
    }

    #[test]
    fn disk_scan_is_blocked_when_any_partition_is_mounted() {
        let devices = vec![
            block("/dev/sda", "sda", None, "disk", false),
            block("/dev/sda1", "sda1", Some("sda"), "part", true),
            block("/dev/sda2", "sda2", Some("sda"), "part", false),
        ];
        assert!(has_mounted_volume(&devices[0], &devices));
        assert!(has_mounted_volume(&devices[1], &devices));
    }

    #[test]
    fn unmounted_partition_can_be_scanned_when_sibling_is_mounted() {
        let devices = vec![
            block("/dev/sda", "sda", None, "disk", false),
            block("/dev/sda1", "sda1", Some("sda"), "part", true),
            block("/dev/sda2", "sda2", Some("sda"), "part", false),
        ];
        assert!(!has_mounted_volume(&devices[2], &devices));
    }

    #[test]
    fn mounted_descendant_blocks_selected_partition_scan() {
        let devices = vec![
            block("/dev/sda", "sda", None, "disk", false),
            block("/dev/sda2", "sda2", Some("sda"), "part", false),
            block("/dev/dm-0", "dm-0", Some("sda2"), "crypt", true),
        ];
        assert!(has_mounted_volume(&devices[1], &devices));
    }
}

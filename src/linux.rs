use std::collections::HashMap;
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Distribution {
    pub id: String,
    pub pretty_name: String,
    pub version: String,
    pub manager: Option<PackageManager>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PackageManager {
    Apt,
    Dnf,
    Yum,
    Pacman,
    Zypper,
    Apk,
    Xbps,
}

#[derive(Clone, Debug)]
pub struct CommandStep {
    pub program: &'static str,
    pub args: &'static [&'static str],
}

#[derive(Clone, Debug)]
pub struct KeyboardShortcutBackup {
    pub backend: String,
    pub original_value: String,
    pub custom_id: Option<String>,
    pub original_custom_name: Option<String>,
    pub original_custom_command: Option<String>,
    pub original_custom_binding: Option<String>,
}

impl PackageManager {
    pub fn label(self) -> &'static str {
        match self {
            Self::Apt => "APT",
            Self::Dnf => "DNF",
            Self::Yum => "YUM",
            Self::Pacman => "Pacman",
            Self::Zypper => "Zypper",
            Self::Apk => "APK",
            Self::Xbps => "XBPS",
        }
    }

    pub fn install_wine_steps(self) -> &'static [CommandStep] {
        match self {
            Self::Apt => &[
                CommandStep {
                    program: "/usr/bin/apt-get",
                    args: &["update"],
                },
                CommandStep {
                    program: "/usr/bin/apt-get",
                    args: &["install", "-y", "wine"],
                },
            ],
            Self::Dnf => &[CommandStep {
                program: "/usr/bin/dnf",
                args: &["install", "-y", "wine"],
            }],
            Self::Yum => &[CommandStep {
                program: "/usr/bin/yum",
                args: &["install", "-y", "wine"],
            }],
            Self::Pacman => &[CommandStep {
                program: "/usr/bin/pacman",
                args: &["-S", "--needed", "--noconfirm", "wine"],
            }],
            Self::Zypper => &[CommandStep {
                program: "/usr/bin/zypper",
                args: &["--non-interactive", "install", "wine"],
            }],
            Self::Apk => &[CommandStep {
                program: "/sbin/apk",
                args: &["add", "wine"],
            }],
            Self::Xbps => &[CommandStep {
                program: "/usr/bin/xbps-install",
                args: &["-Sy", "wine"],
            }],
        }
    }

    pub fn install_storage_tools_steps(self) -> &'static [CommandStep] {
        match self {
            Self::Apt => &[CommandStep {
                // Use the current apt index here. Forcing a network refresh first
                // makes the button fail on machines with a slow or unavailable mirror,
                // even when the requested packages are already indexed locally.
                program: "/usr/bin/apt-get",
                args: &["install", "-y", "smartmontools", "e2fsprogs", "testdisk"],
            }],
            Self::Dnf => &[CommandStep {
                program: "/usr/bin/dnf",
                args: &["install", "-y", "smartmontools", "e2fsprogs", "testdisk"],
            }],
            Self::Yum => &[CommandStep {
                program: "/usr/bin/yum",
                args: &["install", "-y", "smartmontools", "e2fsprogs", "testdisk"],
            }],
            Self::Pacman => &[CommandStep {
                program: "/usr/bin/pacman",
                args: &[
                    "-S",
                    "--needed",
                    "--noconfirm",
                    "smartmontools",
                    "e2fsprogs",
                    "testdisk",
                ],
            }],
            Self::Zypper => &[CommandStep {
                program: "/usr/bin/zypper",
                args: &[
                    "--non-interactive",
                    "install",
                    "smartmontools",
                    "e2fsprogs",
                    "testdisk",
                ],
            }],
            Self::Apk => &[CommandStep {
                program: "/sbin/apk",
                args: &["add", "smartmontools", "e2fsprogs-extra", "testdisk"],
            }],
            Self::Xbps => &[CommandStep {
                program: "/usr/bin/xbps-install",
                args: &["-Sy", "smartmontools", "e2fsprogs", "testdisk"],
            }],
        }
    }
}

pub fn parse_os_release(contents: &str) -> Distribution {
    let mut fields = HashMap::new();
    for line in contents.lines() {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let clean = value.trim().trim_matches(|c| c == '"' || c == '\'');
        fields.insert(key.trim().to_owned(), clean.to_owned());
    }

    let id = fields
        .get("ID")
        .cloned()
        .unwrap_or_else(|| "unknown".to_owned())
        .to_lowercase();
    let like = fields
        .get("ID_LIKE")
        .cloned()
        .unwrap_or_default()
        .to_lowercase();
    let version = fields.get("VERSION_ID").cloned().unwrap_or_default();
    let pretty_name = fields
        .get("PRETTY_NAME")
        .cloned()
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| id.clone());
    let manager = package_manager(&id, &like, &version);
    Distribution {
        id,
        pretty_name,
        version,
        manager,
    }
}

fn package_manager(id: &str, like: &str, version: &str) -> Option<PackageManager> {
    let parents = like.split_whitespace().collect::<Vec<_>>();
    let is_one_of =
        |items: &[&str]| items.contains(&id) || parents.iter().any(|parent| items.contains(parent));

    if is_one_of(&[
        "debian",
        "ubuntu",
        "linuxmint",
        "elementary",
        "pop",
        "zorin",
        "kali",
        "raspbian",
    ]) {
        Some(PackageManager::Apt)
    } else if id == "centos"
        && version
            .split('.')
            .next()
            .and_then(|n| n.parse::<u32>().ok())
            .is_some_and(|major| major < 8)
    {
        Some(PackageManager::Yum)
    } else if is_one_of(&[
        "fedora",
        "rhel",
        "centos",
        "rocky",
        "almalinux",
        "ol",
        "amazon",
    ]) {
        Some(PackageManager::Dnf)
    } else if is_one_of(&["arch", "manjaro", "endeavouros", "artix"]) {
        Some(PackageManager::Pacman)
    } else if is_one_of(&[
        "opensuse",
        "opensuse-leap",
        "opensuse-tumbleweed",
        "suse",
        "sles",
    ]) {
        Some(PackageManager::Zypper)
    } else if id == "alpine" {
        Some(PackageManager::Apk)
    } else if id == "void" {
        Some(PackageManager::Xbps)
    } else {
        None
    }
}

pub fn read_host_os_release() -> Result<Distribution, String> {
    let output = if env::var_os("FLATPAK_ID").is_some() {
        Command::new("flatpak-spawn")
            .args(["--host", "/bin/cat", "/etc/os-release"])
            .output()
            .map_err(|e| format!("Could not start host distro check: {e}"))?
    } else {
        Command::new("/bin/cat")
            .arg("/etc/os-release")
            .output()
            .map_err(|e| format!("Could not read /etc/os-release: {e}"))?
    };
    output_to_text(&output).map(|contents| parse_os_release(&contents))
}

pub fn run_steps(steps: &[CommandStep]) -> Result<String, String> {
    for step in steps {
        let mut command = privileged_command(step.program, step.args)?;
        let output = command
            .env("DEBIAN_FRONTEND", "noninteractive")
            .output()
            .map_err(|e| format!("Could not start the system command: {e}"))?;
        output_to_text(&output)?;
    }
    Ok("System operation completed.".to_owned())
}

pub fn run_shutdown(args: &[&str]) -> Result<String, String> {
    let executable = resolve_host_executable(&["shutdown"])?;
    run_privileged(&executable, args)
}

pub fn read_keyboard_shortcut_backup() -> Result<KeyboardShortcutBackup, String> {
    let desktop = run_host_program(
        "/bin/sh",
        &[
            "-c",
            "printf %s \"${XDG_CURRENT_DESKTOP:-${XDG_SESSION_DESKTOP:-}}\"",
        ],
    )?;
    let desktop = output_to_text(&desktop)?.to_lowercase();
    let (backend, schema, key) = if desktop.contains("cinnamon") {
        (
            "cinnamon",
            "org.cinnamon.desktop.keybindings",
            "custom-list",
        )
    } else if desktop.contains("gnome") {
        (
            "gnome",
            "org.gnome.desktop.wm.keybindings",
            "switch-input-source",
        )
    } else {
        return Err(
            "System-wide language shortcuts are supported on GNOME and Cinnamon desktops."
                .to_owned(),
        );
    };

    let input_schema = if backend == "cinnamon" {
        "org.cinnamon.desktop.input-sources"
    } else {
        "org.gnome.desktop.input-sources"
    };
    let sources = run_host_program("gsettings", &["get", input_schema, "sources"])?;
    let sources = output_to_text(&sources)?;
    if sources.matches("(").count() < 2 {
        return Err(
            "Add at least two keyboard input sources in Linux settings before enabling a language switch key."
                .to_owned(),
        );
    }

    let current = run_host_program("gsettings", &["get", schema, key])?;
    let original_value = output_to_text(&current)?.trim().to_owned();
    if backend == "cinnamon" {
        let listed_ids = parse_gvariant_strings(&original_value);
        for index in 0..1000 {
            let id = format!("custom{index}");
            if listed_ids.iter().any(|listed| listed == &id) {
                continue;
            }
            let name = get_cinnamon_custom_value(&id, "name")?;
            let command = get_cinnamon_custom_value(&id, "command")?;
            let binding = get_cinnamon_custom_value(&id, "binding")?;
            if name.trim() == "''"
                && command.trim() == "''"
                && matches!(binding.trim(), "@as []" | "[]")
            {
                return Ok(KeyboardShortcutBackup {
                    backend: backend.to_owned(),
                    original_value,
                    custom_id: Some(id),
                    original_custom_name: Some(name.trim().to_owned()),
                    original_custom_command: Some(command.trim().to_owned()),
                    original_custom_binding: Some(binding.trim().to_owned()),
                });
            }
        }
        return Err("Could not find an unused Cinnamon global shortcut slot.".to_owned());
    }

    Ok(KeyboardShortcutBackup {
        backend: backend.to_owned(),
        original_value,
        custom_id: None,
        original_custom_name: None,
        original_custom_command: None,
        original_custom_binding: None,
    })
}

pub fn set_keyboard_language_shortcut(
    backup: &KeyboardShortcutBackup,
    accelerator: &str,
) -> Result<String, String> {
    match backup.backend.as_str() {
        "gnome" => {
            let value = if accelerator.starts_with("xkb:") {
                return Err("GNOME requires a key plus any modifier keys.".to_owned());
            } else {
                format!("[{}]", gvariant_string(accelerator))
            };
            set_gsettings_value(
                "org.gnome.desktop.wm.keybindings",
                "switch-input-source",
                &value,
            )?;
            Ok("The GNOME input-source shortcut was updated.".to_owned())
        }
        "cinnamon" => {
            let id = backup.custom_id.as_deref().ok_or_else(|| {
                "The saved Cinnamon shortcut slot is missing. Restore the previous setting and try again.".to_owned()
            })?;
            if accelerator.starts_with("xkb:") || accelerator.is_empty() {
                return Err("Choose a shortcut that includes a non-modifier key.".to_owned());
            }
            let custom_list = run_host_program(
                "gsettings",
                &["get", "org.cinnamon.desktop.keybindings", "custom-list"],
            )?;
            let custom_list = output_to_text(&custom_list)?.trim().to_owned();
            let mut ids = parse_gvariant_strings(&custom_list);
            let prior_name = get_cinnamon_custom_value(id, "name")?;
            let prior_command = get_cinnamon_custom_value(id, "command")?;
            let prior_binding = get_cinnamon_custom_value(id, "binding")?;
            let update = (|| {
                set_cinnamon_custom_value(
                    id,
                    "name",
                    &gvariant_string("Geng-Ultimate language switch"),
                )?;
                set_cinnamon_custom_value(
                    id,
                    "command",
                    &gvariant_string(CINNAMON_SWITCH_COMMAND),
                )?;
                set_cinnamon_custom_value(
                    id,
                    "binding",
                    &format!("[{}]", gvariant_string(accelerator)),
                )?;

                if !ids.iter().any(|listed| listed == id) {
                    ids.push(id.to_owned());
                }
                set_gsettings_value(
                    "org.cinnamon.desktop.keybindings",
                    "custom-list",
                    &format!(
                        "[{}]",
                        ids.iter()
                            .map(|id| gvariant_string(id))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ),
                )
            })();
            if let Err(error) = update {
                let _ = set_gsettings_value(
                    "org.cinnamon.desktop.keybindings",
                    "custom-list",
                    &custom_list,
                );
                let _ = set_cinnamon_custom_value(id, "name", &prior_name);
                let _ = set_cinnamon_custom_value(id, "command", &prior_command);
                let _ = set_cinnamon_custom_value(id, "binding", &prior_binding);
                return Err(error);
            }
            Ok("The Cinnamon system-wide language shortcut was updated.".to_owned())
        }
        _ => Err("The detected desktop does not support this setting.".to_owned()),
    }
}

pub fn restore_keyboard_language_shortcut(
    backup: &KeyboardShortcutBackup,
) -> Result<String, String> {
    let (schema, key) = match backup.backend.as_str() {
        "gnome" => ("org.gnome.desktop.wm.keybindings", "switch-input-source"),
        "cinnamon" if backup.custom_id.is_some() => {
            restore_cinnamon_custom_shortcut(backup)?;
            return Ok("The previous Linux language-switch shortcut was restored.".to_owned());
        }
        // Restore compatibility with settings saved by the earlier development build.
        "cinnamon" => ("org.cinnamon.desktop.input-sources", "xkb-options"),
        _ => return Err("The previous desktop shortcut setting is unknown.".to_owned()),
    };
    set_gsettings_value(schema, key, &backup.original_value)?;
    Ok("The previous Linux language-switch shortcut was restored.".to_owned())
}

fn set_gsettings_value(schema: &str, key: &str, value: &str) -> Result<(), String> {
    let output = run_host_program("gsettings", &["set", schema, key, value])?;
    output_to_text(&output).map(|_| ())
}

fn parse_gvariant_strings(value: &str) -> Vec<String> {
    let mut values = Vec::new();
    let mut current = String::new();
    let mut in_string = false;
    let mut escaped = false;
    for character in value.chars() {
        if in_string {
            if escaped {
                current.push(character);
                escaped = false;
            } else if character == '\\' {
                escaped = true;
            } else if character == '\'' {
                values.push(std::mem::take(&mut current));
                in_string = false;
            } else {
                current.push(character);
            }
        } else if character == '\'' {
            in_string = true;
        }
    }
    values
}

const CINNAMON_CUSTOM_SCHEMA: &str = "org.cinnamon.desktop.keybindings.custom-keybinding";
const CINNAMON_CUSTOM_ROOT: &str = "/org/cinnamon/desktop/keybindings/custom-keybindings";
const CINNAMON_SWITCH_COMMAND: &str = "/bin/sh -c 'current=$(gsettings get org.cinnamon.desktop.input-sources current | sed \"s/^uint32 //\"); count=$(gsettings get org.cinnamon.desktop.input-sources sources | tr -cd \"(\" | wc -c); [ \"$count\" -gt 1 ] || exit 0; next=$(( (current + 1) % count )); gsettings set org.cinnamon.desktop.input-sources current \"$next\"'";

fn cinnamon_custom_schema_path(id: &str) -> String {
    format!("{CINNAMON_CUSTOM_SCHEMA}:{CINNAMON_CUSTOM_ROOT}/{id}/")
}

fn get_cinnamon_custom_value(id: &str, key: &str) -> Result<String, String> {
    let schema_path = cinnamon_custom_schema_path(id);
    let output = run_host_program("gsettings", &["get", &schema_path, key])?;
    output_to_text(&output).map(|value| value.trim().to_owned())
}

fn set_cinnamon_custom_value(id: &str, key: &str, value: &str) -> Result<(), String> {
    let schema_path = cinnamon_custom_schema_path(id);
    set_gsettings_value(&schema_path, key, value)
}

fn restore_cinnamon_custom_shortcut(backup: &KeyboardShortcutBackup) -> Result<(), String> {
    let id = backup
        .custom_id
        .as_deref()
        .ok_or_else(|| "Saved shortcut slot is missing.".to_owned())?;
    let output = run_host_program(
        "gsettings",
        &["get", "org.cinnamon.desktop.keybindings", "custom-list"],
    )?;
    let mut ids = parse_gvariant_strings(&output_to_text(&output)?);
    ids.retain(|listed| listed != id);
    set_gsettings_value(
        "org.cinnamon.desktop.keybindings",
        "custom-list",
        &format!(
            "[{}]",
            ids.iter()
                .map(|id| gvariant_string(id))
                .collect::<Vec<_>>()
                .join(", ")
        ),
    )?;
    for (key, value) in [
        ("name", backup.original_custom_name.as_deref()),
        ("command", backup.original_custom_command.as_deref()),
        ("binding", backup.original_custom_binding.as_deref()),
    ] {
        if let Some(value) = value {
            set_cinnamon_custom_value(id, key, value)?;
        }
    }
    Ok(())
}

fn gvariant_string(value: &str) -> String {
    format!(
        "'{}'",
        value
            .replace('\\', "\\\\")
            .replace('\'', "\\'")
            .replace('\n', "\\n")
    )
}

pub fn clear_junk_and_ram() -> Result<String, String> {
    const CLEAN_USER_FILES: &str = r#"
set -eu
trash="${XDG_DATA_HOME:-$HOME/.local/share}/Trash"
for directory in "$trash/files" "$trash/info"; do
  if [ -d "$directory" ]; then
    find "$directory" -mindepth 1 -maxdepth 1 -exec rm -rf -- {} +
  fi
done
thumbnails="${XDG_CACHE_HOME:-$HOME/.cache}/thumbnails"
if [ -d "$thumbnails" ]; then
  find "$thumbnails" -mindepth 1 -maxdepth 1 -exec rm -rf -- {} +
fi
"#;
    run_host_program("/bin/sh", &["-c", CLEAN_USER_FILES])
        .and_then(|output| output_to_text(&output))
        .map_err(|error| format!("Could not clear trash and thumbnail cache: {error}"))?;

    match run_privileged(
        "/bin/sh",
        &["-c", "sync; echo 3 > /proc/sys/vm/drop_caches"],
    ) {
        Ok(_) => Ok("Trash, thumbnails, and reclaimable system caches were cleared.".to_owned()),
        Err(error) => Err(format!(
            "Trash and thumbnails were cleared, but the RAM cache operation failed: {error}"
        )),
    }
}

pub fn launch_system_monitor() -> Result<String, String> {
    let executable = resolve_host_executable(&[
        "gnome-system-monitor",
        "mate-system-monitor",
        "xfce4-taskmanager",
        "plasma-systemmonitor",
        "ksysguard",
        "lxtask",
    ])?;
    launch_host_program(&executable, &[])?;
    Ok("System Monitor opened.".to_owned())
}

pub fn launch_windows_program(path: &Path) -> Result<String, String> {
    if !path.is_file()
        || !path
            .extension()
            .is_some_and(|extension| extension.eq_ignore_ascii_case("exe"))
    {
        return Err("Select a valid .exe file.".to_owned());
    }
    let wine = resolve_host_executable(&["wine", "wine64", "wine-stable", "wine64-stable"])?;
    let version = run_host_program(&wine, &["--version"])?;
    if !version.status.success() {
        return Err(output_to_text(&version).unwrap_err());
    }
    launch_host_program(&wine, &[path.to_string_lossy().as_ref()])?;
    Ok(format!(
        "Started with {}.",
        String::from_utf8_lossy(&version.stdout).trim()
    ))
}

pub(crate) fn resolve_host_executable(candidates: &[&str]) -> Result<String, String> {
    let candidates = candidates.join(" ");
    let script = format!(
        "for program in {candidates}; do command -v \"$program\" && exit 0; done; exit 127"
    );
    let output = run_host_program("/bin/sh", &["-c", &script])?;
    if !output.status.success() {
        return Err("Required program is not installed on this Linux system.".to_owned());
    }
    String::from_utf8_lossy(&output.stdout)
        .lines()
        .next()
        .map(str::trim)
        .filter(|path| !path.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| "Could not locate the required program on the host.".to_owned())
}

pub(crate) fn run_host_program(program: &str, args: &[&str]) -> Result<Output, String> {
    let mut command = if env::var_os("FLATPAK_ID").is_some() {
        let mut command = Command::new("flatpak-spawn");
        command.arg("--host").arg(program);
        command
    } else {
        Command::new(program)
    };
    command
        .args(args)
        .output()
        .map_err(|error| format!("Could not start {program}: {error}"))
}

fn launch_host_program(program: &str, args: &[&str]) -> Result<(), String> {
    let mut command = if env::var_os("FLATPAK_ID").is_some() {
        let mut command = Command::new("flatpak-spawn");
        command.arg("--host").arg(program);
        command
    } else {
        Command::new(program)
    };
    command
        .args(args)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("Could not launch {program}: {error}"))
}

fn run_privileged(program: &str, args: &[&str]) -> Result<String, String> {
    let output = run_privileged_output(program, args)?;
    output_to_text(&output)
}

pub(crate) fn run_privileged_output(program: &str, args: &[&str]) -> Result<Output, String> {
    privileged_command(program, args)?
        .output()
        .map_err(|error| format!("Could not start administrator command: {error}"))
}

pub(crate) fn privileged_command(program: &str, args: &[&str]) -> Result<Command, String> {
    if let Ok(sudo) = resolve_host_executable(&["sudo"]) {
        let askpass = administrator_askpass_path()?;
        let mut command = if env::var_os("FLATPAK_ID").is_some() {
            let mut command = Command::new("flatpak-spawn");
            command.arg("--host").arg("--watch-bus").arg(sudo);
            command
        } else {
            Command::new(sudo)
        };
        command
            .args(["-A", "-p", "", "--", program])
            .args(args)
            .env("SUDO_ASKPASS", askpass);
        return Ok(command);
    }

    let pkexec = resolve_host_executable(&["pkexec"])?;
    let mut command = if env::var_os("FLATPAK_ID").is_some() {
        let mut command = Command::new("flatpak-spawn");
        command
            .arg("--host")
            // Tie host operations to this process so cancelling a disk scan or closing
            // the app does not leave a privileged scan or package operation running.
            .arg("--watch-bus")
            .arg(pkexec)
            .arg(program);
        command
    } else {
        let mut command = Command::new(pkexec);
        command.arg(program);
        command
    };
    command.args(args);
    Ok(command)
}

fn administrator_askpass_path() -> Result<PathBuf, String> {
    use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

    let home = env::var_os("HOME").map(PathBuf::from).ok_or_else(|| {
        "Could not locate the user home directory for the secure administrator prompt.".to_owned()
    })?;
    let directory = home.join("Geng-Ultimate").join(".admin-auth");
    fs::create_dir_all(&directory).map_err(|error| {
        format!("Could not create the administrator prompt helper directory: {error}")
    })?;
    let metadata = fs::symlink_metadata(&directory).map_err(|error| {
        format!("Could not inspect the administrator prompt helper directory: {error}")
    })?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err("The administrator prompt helper path is not a safe directory.".to_owned());
    }
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).map_err(|error| {
        format!("Could not secure the administrator prompt helper directory: {error}")
    })?;

    let launcher = if env::var_os("FLATPAK_ID").is_some() {
        let flatpak = resolve_host_executable(&["flatpak"])?;
        format!(
            "exec {} run --command=geng-ultimate io.github.gtzx26.GengUltimate --askpass\n",
            shell_quote(&flatpak)
        )
    } else {
        let executable = env::current_exe().map_err(|error| {
            format!("Could not locate Geng-Ultimate for its password prompt: {error}")
        })?;
        format!(
            "exec {} --askpass\n",
            shell_quote(&executable.to_string_lossy())
        )
    };
    let script = format!("#!/bin/sh\n{launcher}");
    let helper = directory.join("askpass");
    let temporary = directory.join(format!("askpass.{}", std::process::id()));
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o700)
        .open(&temporary)
        .or_else(|error| {
            if error.kind() == std::io::ErrorKind::AlreadyExists {
                fs::remove_file(&temporary)?;
                fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .mode(0o700)
                    .open(&temporary)
            } else {
                Err(error)
            }
        })
        .map_err(|error| format!("Could not prepare the administrator password prompt: {error}"))?;
    use std::io::Write as _;
    if let Err(error) = file.write_all(script.as_bytes()) {
        let _ = fs::remove_file(&temporary);
        return Err(format!(
            "Could not write the administrator password prompt: {error}"
        ));
    }
    drop(file);
    fs::rename(&temporary, &helper)
        .map_err(|error| format!("Could not install the administrator password prompt: {error}"))?;
    Ok(helper)
}

fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn output_to_text(output: &Output) -> Result<String, String> {
    if !output.status.success() {
        return Err(command_failure(output));
    }
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    Ok(if stdout.trim().is_empty() {
        stderr.into_owned()
    } else {
        stdout.into_owned()
    })
}

pub(crate) fn command_failure(output: &Output) -> String {
    let detail = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    let detail = if detail.is_empty() {
        String::from_utf8_lossy(&output.stdout).trim().to_owned()
    } else {
        detail
    };
    if !detail.is_empty() {
        return detail;
    }
    match output.status.code() {
        Some(126) => "Administrator authentication was canceled or denied.".to_owned(),
        Some(127) => {
            "The administrator command could not start. Check that a polkit authentication agent is running.".to_owned()
        }
        _ => format!("Command exited with {}", output.status),
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_os_release, PackageManager};

    #[test]
    fn detects_mint_as_apt_based() {
        let distro = parse_os_release("ID=linuxmint\nID_LIKE=\"ubuntu debian\"\nVERSION_ID=22.3\nPRETTY_NAME=\"Linux Mint 22.3 (Zena)\"\n");
        assert_eq!(distro.pretty_name, "Linux Mint 22.3 (Zena)");
        assert_eq!(distro.manager, Some(PackageManager::Apt));
    }

    #[test]
    fn detects_old_centos_yum_and_arch_pacman() {
        assert_eq!(
            parse_os_release("ID=centos\nVERSION_ID=7\n").manager,
            Some(PackageManager::Yum)
        );
        assert_eq!(
            parse_os_release("ID=arch\n").manager,
            Some(PackageManager::Pacman)
        );
    }

    #[test]
    fn unsupported_distro_has_no_commands() {
        assert_eq!(parse_os_release("ID=guix\n").manager, None);
    }
}

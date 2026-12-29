#!/usr/bin/env bash
# Geng_Installer.sh — validate, build only missing artifacts, and create the install ZIP.
# Run as a normal user. sudo itself handles authentication; no password is saved.
set -Eeuo pipefail

SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
ZIP_OUTPUT="${GENG_ULTIMATE_ZIP_OUTPUT:-${HOME}/พื้นโต๊ะ/Geng-Ultimate(Install).zip}"
OUTPUT_PARENT="$(dirname -- "$ZIP_OUTPUT")"
LEGACY_SOURCE_DIR="${GENG_ULTIMATE_SOURCE_DIR:-${HOME}/พื้นโต๊ะ/Geng-Ultimate_All}"
OUTPUT_DIR=""
PROJECT_DIR=""
SOURCE_PROJECT_DIR=""
LOG_FILE=""
PROGRESS_FD=""
PROGRESS_PID=""
TEMP_DIR=""
ZIP_PUBLISH_DIR=""

say() { printf '\n==> %s\n' "$*"; }

notify_error() {
  local message="$1"
  printf '\nERROR: %s\n' "$message" >&2
  if command -v zenity >/dev/null 2>&1 && [[ -n "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ]]; then
    zenity --error --title='Geng-Ultimate Installer Builder' --text="$message" 2>/dev/null || true
  fi
}

pause_for_enter() {
  if [[ -t 0 ]]; then
    read -r -p 'Press Enter to close / กด Enter เพื่อปิด...' _ || true
  elif command -v zenity >/dev/null 2>&1 && [[ -n "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ]]; then
    zenity --info --title='Geng-Ultimate Installer Builder' --text='Finished. Close this window to exit. / เสร็จแล้ว ปิดหน้าต่างนี้เพื่อออก' 2>/dev/null || true
  fi
}

fail() {
  notify_error "$1"
  stop_progress
  pause_for_enter
  exit 1
}

LEGACY_SOURCE_REAL="$(realpath -m -- "$LEGACY_SOURCE_DIR")"
ZIP_OUTPUT_REAL="$(realpath -m -- "$ZIP_OUTPUT")"
[[ "$LEGACY_SOURCE_REAL" != '/' ]] || fail 'Refusing to use the filesystem root as the legacy source directory.'
case "$ZIP_OUTPUT_REAL/" in
  "$LEGACY_SOURCE_REAL/"*) fail 'The ZIP destination must be outside Geng-Ultimate_All; that folder is kept read-only as a source.' ;;
esac

check_internet() {
  if command -v curl >/dev/null 2>&1; then
    curl --fail --silent --show-error --location --connect-timeout 6 --max-time 12 \
      -o /dev/null 'https://dl.flathub.org/repo/flathub.flatpakrepo'
  elif command -v wget >/dev/null 2>&1; then
    wget --quiet --spider --timeout=10 'https://dl.flathub.org/repo/flathub.flatpakrepo'
  else
    timeout 8 bash -c ':</dev/tcp/dl.flathub.org/443' 2>/dev/null
  fi
}

start_progress() {
  [[ -n "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ]] || return 0
  command -v zenity >/dev/null 2>&1 || return 0
  local fifo="$TEMP_DIR/progress.fifo"
  mkfifo "$fifo"
  zenity --progress --title='Geng-Ultimate Installer Builder' --text='Preparing…' \
    --percentage=0 --width=520 --auto-close <"$fifo" >/dev/null 2>&1 &
  PROGRESS_PID=$!
  exec 3>"$fifo"
  PROGRESS_FD=3
  rm -f -- "$fifo"
}

progress() {
  local percent="$1" message="$2"
  printf '[%3s%%] %s\n' "$percent" "$message"
  if [[ -n "$PROGRESS_FD" ]]; then
    { printf '# %s\n' "$message"; printf '%s\n' "$percent"; } >&3 || true
  fi
}

stop_progress() {
  if [[ -n "$PROGRESS_FD" ]]; then
    { printf '# Finished\n100\n'; } >&3 || true
    exec 3>&- || true
    PROGRESS_FD=""
  fi
  if [[ -n "$PROGRESS_PID" ]]; then
    wait "$PROGRESS_PID" 2>/dev/null || true
    PROGRESS_PID=""
  fi
}

run_logged() {
  local description="$1" percent="$2"
  shift 2
  progress "$percent" "$description"
  if "$@" 2>&1 | tee -a "$LOG_FILE"; then
    return 0
  fi
  return 1
}

# Architecture is the only unconditional preflight; network, APT, and sudo are
# requested only when a missing artifact actually requires downloads/building.
[[ "$(uname -s)" == 'Linux' && "$(uname -m)" == 'x86_64' ]] \
  || fail 'This script requires Linux x86_64. / สคริปต์นี้ต้องใช้ Linux x86_64'

mkdir -p -- "$OUTPUT_PARENT" || fail "Could not create output directory: $OUTPUT_PARENT"
TEMP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/geng-installer.XXXXXX")"
OUTPUT_DIR="$TEMP_DIR/release"
mkdir -p -- "$OUTPUT_DIR" "$TEMP_DIR/archive-members"
LOG_FILE="$OUTPUT_PARENT/Geng_Installer.log"
: > "$LOG_FILE"
trap 'stop_progress; [[ -z "${TEMP_DIR:-}" ]] || rm -rf -- "$TEMP_DIR"; [[ -z "${ZIP_PUBLISH_DIR:-}" ]] || rm -rf -- "$ZIP_PUBLISH_DIR"' EXIT

BASIC_NEED_PACKAGES=()
for pair in 'python3:python3' 'zip:zip' 'unzip:unzip' 'sha256sum:coreutils' 'install:coreutils'; do
  command_name="${pair%%:*}"
  package_name="${pair#*:}"
  if ! command -v "$command_name" >/dev/null 2>&1; then
    [[ " ${BASIC_NEED_PACKAGES[*]} " == *" $package_name "* ]] || BASIC_NEED_PACKAGES+=("$package_name")
  fi
done
if ((${#BASIC_NEED_PACKAGES[@]})); then
  command -v apt-get >/dev/null 2>&1 || fail 'APT is required to install ZIP validation tools. / ต้องใช้ APT เพื่อติดตั้งเครื่องมือตรวจ ZIP'
  command -v sudo >/dev/null 2>&1 || fail 'sudo is required to install missing tools. / ต้องมี sudo เพื่อติดตั้งเครื่องมือที่ขาด'
  check_internet || fail 'No internet connection. / ขาดการเชื่อมต่ออินเทอร์เน็ต'
  sudo -v || fail 'Administrator authentication failed. / ยืนยันสิทธิ์ผู้ดูแลระบบไม่สำเร็จ'
  sudo -n apt-get update 2>&1 | tee -a "$LOG_FILE" || fail 'APT update failed. / อัปเดตรายการแพ็กเกจไม่สำเร็จ'
  sudo -n apt-get install -y ca-certificates "${BASIC_NEED_PACKAGES[@]}" 2>&1 | tee -a "$LOG_FILE" \
    || fail 'Could not install ZIP validation tools. / ติดตั้งเครื่องมือตรวจ ZIP ไม่สำเร็จ'
fi

say "ZIP destination: $ZIP_OUTPUT"
say "Legacy source folder (read-only): $LEGACY_SOURCE_DIR"
DESTINATION_FILES=(
  'User_Installer.sh'
  'Geng-Ultimate.flatpak'
  'Geng-Ultimate.flatpak.sha256'
  'GNOME-Platform-51.flatpak'
  'GNOME-Platform-51.flatpak.sha256'
  'README-INSTALL.txt'
)
ARCHIVE_SEED_DIR="$TEMP_DIR/archive-members"
if [[ -e "$ZIP_OUTPUT" || -L "$ZIP_OUTPUT" ]]; then
  [[ -f "$ZIP_OUTPUT" && ! -L "$ZIP_OUTPUT" ]] || fail "Existing ZIP path is not a regular file; refusing to replace it: $ZIP_OUTPUT"
  unzip -tq "$ZIP_OUTPUT" >/dev/null || fail "Existing ZIP is corrupt; it has been left untouched: $ZIP_OUTPUT"
fi
python3 - "$ARCHIVE_SEED_DIR" "$ZIP_OUTPUT" '' <<'PY' || fail 'Could not read existing ZIP members safely.'
from pathlib import PurePosixPath
from zipfile import ZipFile
import os, stat, sys

out_dir, current_zip, legacy_zip = sys.argv[1:]
expected = {
    'User_Installer.sh',
    'Geng-Ultimate.flatpak',
    'Geng-Ultimate.flatpak.sha256',
    'GNOME-Platform-51.flatpak',
    'GNOME-Platform-51.flatpak.sha256',
    'README-INSTALL.txt',
}
aliases = {'Install-GU.sh': 'User_Installer.sh'}
sources = []
for path in (current_zip, legacy_zip):
    if path and os.path.isfile(path):
        sources.append(path)
selected = {}
for archive_path in sources:
    with ZipFile(archive_path) as archive:
        matches = {name: [] for name in expected}
        for info in archive.infolist():
            if info.is_dir():
                continue
            basename = PurePosixPath(info.filename).name
            name = aliases.get(basename, basename)
            if name in expected:
                matches[name].append(info)
        for name, infos in matches.items():
            if not infos or name in selected:
                continue
            infos.sort(key=lambda info: (
                0 if PurePosixPath(info.filename).name == name else 1,
                info.filename.count('/'),
                info.filename,
            ))
            info = infos[0]
            mode = (info.external_attr >> 16) & 0xFFFF
            if stat.S_ISLNK(mode):
                raise SystemExit(f'Expected ZIP member is a symlink; refusing to use it: {info.filename}')
            data = archive.read(info)
            if not data:
                raise SystemExit(f'Existing ZIP member is empty; refusing to replace it: {name}')
            selected[name] = data
for name, data in selected.items():
    target = os.path.join(out_dir, name)
    with open(target, 'wb') as stream:
        stream.write(data)
    print(f'PRESERVED ZIP MEMBER: {name} ({len(data)} bytes)')
PY
for destination_file in "${DESTINATION_FILES[@]}"; do
  if [[ -s "$ARCHIVE_SEED_DIR/$destination_file" ]]; then
    install -m 0644 -- "$ARCHIVE_SEED_DIR/$destination_file" "$OUTPUT_DIR/$destination_file" \
      || fail "Could not stage existing ZIP member without altering its contents: $destination_file"
  fi
done

copy_source_if_missing() {
  local name="$1" source
  shift
  if [[ -e "$OUTPUT_DIR/$name" || -L "$OUTPUT_DIR/$name" ]]; then
    [[ -s "$OUTPUT_DIR/$name" && ! -L "$OUTPUT_DIR/$name" ]] \
      || fail "An existing archive member is empty or not a regular staged file; refusing to overwrite: $name"
    return 0
  fi
  for source in "$@"; do
    if [[ -f "$source" && ! -L "$source" && -s "$source" ]]; then
      install -m 0644 -- "$source" "$OUTPUT_DIR/$name" \
        || fail "Could not stage source file $source as $name"
      printf 'COPIED MISSING MEMBER: %s <- %s\n' "$name" "$source" | tee -a "$LOG_FILE"
      return 0
    fi
  done
  printf 'NO SOURCE FOUND YET: %s\n' "$name" | tee -a "$LOG_FILE"
  return 1
}

SOURCE_DIRS=(
  "$LEGACY_SOURCE_DIR"
  "$LEGACY_SOURCE_DIR/Geng-Ultimate_(Install)"
  "$LEGACY_SOURCE_DIR/Geng-Ultimate"
  "$SCRIPT_DIR"
)
stage_known_sources() {
  local name dir
  local candidates=()
  for dir in "${SOURCE_DIRS[@]}"; do candidates+=("$dir/User_Installer.sh"); done
  for dir in "${SOURCE_DIRS[@]}"; do candidates+=("$dir/Install-GU.sh"); done
  copy_source_if_missing 'User_Installer.sh' "${candidates[@]}" || true
  for name in 'Geng-Ultimate.flatpak' 'Geng-Ultimate.flatpak.sha256' \
              'GNOME-Platform-51.flatpak' 'GNOME-Platform-51.flatpak.sha256' 'README-INSTALL.txt'; do
    candidates=()
    for dir in "${SOURCE_DIRS[@]}"; do candidates+=("$dir/$name"); done
    copy_source_if_missing "$name" "${candidates[@]}" || true
  done
}

publish_flat_zip() {
  local staging
  local name
  for name in "${DESTINATION_FILES[@]}"; do
    [[ -f "$OUTPUT_DIR/$name" && ! -L "$OUTPUT_DIR/$name" && -s "$OUTPUT_DIR/$name" ]] \
      || fail "Cannot publish; missing, empty, or non-regular staged file: $name"
  done
  python3 - "$OUTPUT_DIR/Geng-Ultimate.flatpak.sha256" 'Geng-Ultimate.flatpak' <<'PY' || fail 'App checksum sidecar has an unexpected format or filename.'
import re, sys
path, expected = sys.argv[1:]
lines = open(path, encoding='ascii').read().splitlines()
if len(lines) != 1 or not re.fullmatch(r'[0-9a-fA-F]{64}  ' + re.escape(expected), lines[0]):
    raise SystemExit('Expected exactly one SHA-256 line for the app bundle basename.')
PY
  python3 - "$OUTPUT_DIR/GNOME-Platform-51.flatpak.sha256" 'GNOME-Platform-51.flatpak' <<'PY' || fail 'Runtime checksum sidecar has an unexpected format or filename.'
import re, sys
path, expected = sys.argv[1:]
lines = open(path, encoding='ascii').read().splitlines()
if len(lines) != 1 or not re.fullmatch(r'[0-9a-fA-F]{64}  ' + re.escape(expected), lines[0]):
    raise SystemExit('Expected exactly one SHA-256 line for the runtime bundle basename.')
PY
  (cd "$OUTPUT_DIR" && sha256sum --check Geng-Ultimate.flatpak.sha256 && sha256sum --check GNOME-Platform-51.flatpak.sha256) >>"$LOG_FILE" 2>&1 \
    || fail 'An app/runtime bundle checksum is invalid; existing archive was not replaced.'
  bash -n "$OUTPUT_DIR/User_Installer.sh" || fail 'User_Installer.sh has a Bash syntax error.'
  chmod 755 -- "$OUTPUT_DIR/User_Installer.sh"
  ZIP_PUBLISH_DIR="$(mktemp -d "$OUTPUT_PARENT/.geng-installer-publish.XXXXXX")" \
    || fail 'Could not create a ZIP staging directory next to the destination.'
  staging="$ZIP_PUBLISH_DIR/Geng-Ultimate(Install).zip"
  (cd "$OUTPUT_DIR" && zip -0 -q "$staging" "${DESTINATION_FILES[@]}") \
    || fail 'Could not create the root-level install ZIP.'
  unzip -tq "$staging" >/dev/null || fail 'The new installer ZIP failed its integrity test.'
  python3 - "$staging" <<'PY'
from zipfile import ZipFile
import sys
expected = {
    'User_Installer.sh', 'Geng-Ultimate.flatpak', 'Geng-Ultimate.flatpak.sha256',
    'GNOME-Platform-51.flatpak', 'GNOME-Platform-51.flatpak.sha256', 'README-INSTALL.txt',
}
with ZipFile(sys.argv[1]) as archive:
    actual = set(archive.namelist())
    for name in expected:
        data = archive.read(name)
        if not data:
            raise SystemExit(f'ZIP member is empty: {name}')
if actual != expected:
    raise SystemExit(f'Unexpected ZIP members. Missing={sorted(expected-actual)} Extra={sorted(actual-expected)}')
print('ZIP has exactly six non-empty root-level members.')
PY
  mv -f -- "$staging" "$ZIP_OUTPUT" || fail 'Atomic publication of the validated ZIP failed.'
  rmdir -- "$ZIP_PUBLISH_DIR"
  ZIP_PUBLISH_DIR=''
}

stage_known_sources
if [[ -s "$OUTPUT_DIR/Geng-Ultimate.flatpak" && ! -s "$OUTPUT_DIR/Geng-Ultimate.flatpak.sha256" ]]; then
  (cd "$OUTPUT_DIR" && sha256sum Geng-Ultimate.flatpak > Geng-Ultimate.flatpak.sha256) \
    || fail 'Could not create the missing app checksum sidecar.'
fi
if [[ -s "$OUTPUT_DIR/GNOME-Platform-51.flatpak" && ! -s "$OUTPUT_DIR/GNOME-Platform-51.flatpak.sha256" ]]; then
  (cd "$OUTPUT_DIR" && sha256sum GNOME-Platform-51.flatpak > GNOME-Platform-51.flatpak.sha256) \
    || fail 'Could not create the missing runtime checksum sidecar.'
fi
all_members_ready=1
for destination_file in "${DESTINATION_FILES[@]}"; do
  [[ -s "$OUTPUT_DIR/$destination_file" ]] || all_members_ready=0
done
if ((all_members_ready)); then
  say 'All six files are already available; validating and repacking without project build/download.'
  publish_flat_zip
  printf '\nFINAL PACKAGE CHECK: PASS\n  Existing member bytes preserved.\n  ZIP: %s\n  Log: %s\n' "$ZIP_OUTPUT" "$LOG_FILE" | tee -a "$LOG_FILE"
  stop_progress
  printf '\nCompleted successfully.\nInstaller ZIP: %s\nLog: %s\n' "$ZIP_OUTPUT" "$LOG_FILE"
  pause_for_enter
  exit 0
fi

start_progress
progress 5 'Finding the Geng-Ultimate project / กำลังค้นหาโฟลเดอร์โปรเจกต์'

is_project() { [[ -f "$1/packaging/flatpak.yml" && -f "$1/Cargo.toml" && -f "$1/Cargo.lock" && -d "$1/src" && -d "$1/vendor" ]]; }
CANDIDATES=(
  "$SCRIPT_DIR/Geng-Ultimate"
  "$SCRIPT_DIR"
  "$LEGACY_SOURCE_DIR/Geng-Ultimate"
  "$HOME/พื้นโต๊ะ/Geng-Ultimate"
  "$HOME/Desktop/Geng-Ultimate"
  "$HOME/桌面/Geng-Ultimate"
)
for candidate in "${CANDIDATES[@]}"; do
  if is_project "$candidate"; then PROJECT_DIR="$(realpath "$candidate")"; break; fi
done

SOURCE_ZIP=''
if [[ -z "$PROJECT_DIR" ]]; then
  for candidate in \
    "$SCRIPT_DIR/Geng-Ultimate.zip" \
    "$LEGACY_SOURCE_DIR/Geng-Ultimate.zip" \
    "$HOME/พื้นโต๊ะ/Geng-Ultimate.zip" \
    "$HOME/Desktop/Geng-Ultimate.zip"; do
    if [[ -f "$candidate" ]]; then SOURCE_ZIP="$candidate"; break; fi
  done
  if [[ -n "$SOURCE_ZIP" ]]; then
    python3 - "$SOURCE_ZIP" <<'PY' || fail 'Source ZIP contains an unsafe member path or symlink; it was not extracted.'
from pathlib import PurePosixPath
from zipfile import ZipFile
import stat, sys
with ZipFile(sys.argv[1]) as archive:
    for info in archive.infolist():
        name = info.filename.replace('\\', '/')
        path = PurePosixPath(name)
        mode = (info.external_attr >> 16) & 0xFFFF
        if path.is_absolute() or '..' in path.parts or (len(name) > 1 and name[1] == ':'):
            raise SystemExit(f'Unsafe ZIP path: {info.filename}')
        if stat.S_ISLNK(mode):
            raise SystemExit(f'Source ZIP symlinks are not accepted: {info.filename}')
PY
    mkdir -p "$TEMP_DIR/extract"
    unzip -q "$SOURCE_ZIP" -d "$TEMP_DIR/extract" || fail 'Could not extract the source ZIP. / แตก ZIP ต้นฉบับไม่สำเร็จ'
    while IFS= read -r -d '' packaging_dir; do
      candidate="${packaging_dir%/packaging}"
      if is_project "$candidate"; then PROJECT_DIR="$(realpath "$candidate")"; break; fi
    done < <(find "$TEMP_DIR/extract" -type f -path '*/packaging/flatpak.yml' -printf '%h\0')
  fi
fi
if [[ -z "$PROJECT_DIR" ]]; then
  unresolved_files=()
  for required_file in 'User_Installer.sh' 'Geng-Ultimate.flatpak' \
                       'GNOME-Platform-51.flatpak' 'README-INSTALL.txt'; do
    [[ -s "$OUTPUT_DIR/$required_file" ]] || unresolved_files+=("$required_file")
  done
  printf 'Unresolved files (build is allowed only for app/runtime): %s\n' "${unresolved_files[*]:-(none)}" | tee -a "$LOG_FILE" >&2
  printf 'Source locations checked:\n' | tee -a "$LOG_FILE" >&2
  printf '  %s\n' "${SOURCE_DIRS[@]}" | tee -a "$LOG_FILE" >&2
  fail 'The source project is unavailable; missing app/runtime artifacts cannot be built, and unresolved installer/README files cannot be generated.'
fi

SOURCE_PROJECT_DIR="$PROJECT_DIR"
DEST_PROJECT="$OUTPUT_DIR/Geng-Ultimate"
if [[ "$(realpath -m "$PROJECT_DIR")" != "$(realpath -m "$DEST_PROJECT")" ]]; then
  progress 10 'Copying the project into private temporary work space / กำลังคัดลอกโปรเจกต์ไปยังพื้นที่ทำงานชั่วคราว'
  mkdir -p "$DEST_PROJECT"
  cp -a "$PROJECT_DIR/." "$DEST_PROJECT/" || fail 'Could not copy the project. / คัดลอกโปรเจกต์ไม่สำเร็จ'
  PROJECT_DIR="$DEST_PROJECT"
fi

SOURCE_DIRS+=("$SOURCE_PROJECT_DIR")
source_candidates=()
for source_dir in "${SOURCE_DIRS[@]}"; do source_candidates+=("$source_dir/User_Installer.sh"); done
for source_dir in "${SOURCE_DIRS[@]}"; do source_candidates+=("$source_dir/Install-GU.sh"); done
copy_source_if_missing 'User_Installer.sh' "${source_candidates[@]}" || true

for required_source_name in \
  'Geng-Ultimate.flatpak' 'Geng-Ultimate.flatpak.sha256' \
  'GNOME-Platform-51.flatpak' 'GNOME-Platform-51.flatpak.sha256' \
  'README-INSTALL.txt'; do
  source_candidates=()
  for source_dir in "${SOURCE_DIRS[@]}"; do source_candidates+=("$source_dir/$required_source_name"); done
  copy_source_if_missing "$required_source_name" "${source_candidates[@]}" || true
done

for required_file in 'User_Installer.sh' 'README-INSTALL.txt'; do
  [[ -s "$OUTPUT_DIR/$required_file" ]] || {
    printf 'UNRESOLVED: %s\nChecked source locations:\n' "$required_file" | tee -a "$LOG_FILE" >&2
    printf '  %s\n' "${SOURCE_DIRS[@]}" | tee -a "$LOG_FILE" >&2
    fail "Required non-build file is missing from both ZIP and source candidates: $required_file"
  }
done

APP_BUNDLE_OUT="$OUTPUT_DIR/Geng-Ultimate.flatpak"
APP_SUM_OUT="$OUTPUT_DIR/Geng-Ultimate.flatpak.sha256"
RUNTIME_BUNDLE_OUT="$OUTPUT_DIR/GNOME-Platform-51.flatpak"
RUNTIME_SUM_OUT="$OUTPUT_DIR/GNOME-Platform-51.flatpak.sha256"
if [[ -s "$APP_BUNDLE_OUT" && ! -s "$APP_SUM_OUT" ]]; then
  (cd "$OUTPUT_DIR" && sha256sum Geng-Ultimate.flatpak > Geng-Ultimate.flatpak.sha256) \
    || fail 'Could not create the missing app checksum sidecar.'
fi
if [[ -s "$RUNTIME_BUNDLE_OUT" && ! -s "$RUNTIME_SUM_OUT" ]]; then
  (cd "$OUTPUT_DIR" && sha256sum GNOME-Platform-51.flatpak > GNOME-Platform-51.flatpak.sha256) \
    || fail 'Could not create the missing runtime checksum sidecar.'
fi
late_members_ready=1
for destination_file in "${DESTINATION_FILES[@]}"; do
  [[ -s "$OUTPUT_DIR/$destination_file" ]] || late_members_ready=0
done
if ((late_members_ready)); then
  say 'All six members are now available from the ZIP/source; skip project modifications and build tools.'
  publish_flat_zip
  printf '\nFINAL PACKAGE CHECK: PASS\n  Existing member bytes preserved; missing members sourced only.\n  ZIP: %s\n  Log: %s\n' "$ZIP_OUTPUT" "$LOG_FILE" | tee -a "$LOG_FILE"
  stop_progress
  printf '\nCompleted successfully.\nInstaller ZIP: %s\nLog: %s\n' "$ZIP_OUTPUT" "$LOG_FILE"
  pause_for_enter
  exit 0
fi

missing_build_artifacts=()
[[ -s "$APP_BUNDLE_OUT" ]] || missing_build_artifacts+=('Geng-Ultimate.flatpak')
[[ -s "$RUNTIME_BUNDLE_OUT" ]] || missing_build_artifacts+=('GNOME-Platform-51.flatpak')
if ((${#missing_build_artifacts[@]})); then
  printf 'Artifacts unavailable in ZIP/source; build/download fallback needed: %s\n' \
    "${missing_build_artifacts[*]}" | tee -a "$LOG_FILE"
  command -v apt-get >/dev/null 2>&1 \
    || fail 'APT is required by the existing build fallback. / ขั้นตอน build สำรองต้องใช้ APT'
  check_internet \
    || fail 'No internet connection to retrieve missing build artifacts. / ไม่มีอินเทอร์เน็ตเพื่อสร้างหรือดาวน์โหลดไฟล์ที่ขาด'
  BUILD_NEED_PACKAGES=()
  for pair in 'flatpak:flatpak' 'flatpak-builder:flatpak-builder' 'curl:curl' 'gpg:gnupg'; do
    command_name="${pair%%:*}"
    package_name="${pair#*:}"
    if ! command -v "$command_name" >/dev/null 2>&1; then
      [[ " ${BUILD_NEED_PACKAGES[*]} " == *" $package_name "* ]] || BUILD_NEED_PACKAGES+=("$package_name")
    fi
  done
  if ((${#BUILD_NEED_PACKAGES[@]})); then
    command -v sudo >/dev/null 2>&1 || fail 'sudo is required to install build tools. / ต้องมี sudo เพื่อติดตั้งเครื่องมือ build'
    sudo -v || fail 'Administrator authentication failed. / ยืนยันสิทธิ์ผู้ดูแลระบบไม่สำเร็จ'
    sudo -n apt-get update 2>&1 | tee -a "$LOG_FILE" || fail 'APT update failed. / อัปเดตรายการแพ็กเกจไม่สำเร็จ'
    sudo -n apt-get install -y ca-certificates coreutils "${BUILD_NEED_PACKAGES[@]}" 2>&1 | tee -a "$LOG_FILE" \
      || fail 'Could not install build tools. / ติดตั้งเครื่องมือ build ไม่สำเร็จ'
  fi
fi

persist_verified_source_caches() {
  local rel source target expected
  [[ -n "$SOURCE_PROJECT_DIR" ]] || return 0
  case "$SOURCE_PROJECT_DIR/" in "$TEMP_DIR"/*) return 0 ;; esac
  case "$SOURCE_PROJECT_DIR/" in
    "$LEGACY_SOURCE_REAL/"*)
      printf 'Legacy source tree is read-only; verified downloads remain in the user cache: %s\n' \
        "${XDG_CACHE_HOME:-$HOME/.cache}/geng-ultimate/sources" | tee -a "$LOG_FILE"
      return 0
      ;;
  esac
  while IFS='|' read -r rel expected; do
    [[ -n "$rel" ]] || continue
    source="$PROJECT_DIR/$rel"
    target="$SOURCE_PROJECT_DIR/$rel"
    [[ -s "$source" ]] || fail "Verified build cache source is missing: $source"
    printf '%s  %s\n' "$expected" "$source" | sha256sum --check --status \
      || fail "Refusing to persist an unverified source cache: $source"
    if [[ -L "$target" ]]; then fail "Refusing to replace a symlink in the source cache: $target"; fi
    if [[ -s "$target" ]] && printf '%s  %s\n' "$expected" "$target" | sha256sum --check --status; then
      continue
    fi
    install -D -m 0644 -- "$source" "$target" \
      || fail "Could not preserve verified offline source cache: $target"
    printf 'PERSISTED VERIFIED SOURCE CACHE: %s\n' "$target" | tee -a "$LOG_FILE"
  done <<'CACHE_HASHES'
build/sources/yt-dlp_linux|767ba9dce7052aa196f8b12652f433d76de128ba168966fa84b6394d5e6c6795
build/sources/ffmpeg-9.0.2/ffmpeg-9.0.2.tar.xz|8c3850283eb25fa026482078a04051e0be17347b09ef81a0849bec15a96e002e
build/sources/ffmpeg-9.0.2/ffmpeg-9.0.2.tar.xz.asc|d617fd94ea354dadd2a8bb16243d37c44e1e9729b06b6ad58fe30bfb0fa943f2
build/sources/ffmpeg-9.0.2/ffmpeg-devel.asc|397b3becedcd5a98769967ff1ff8501ddc89f8368b8f766e4701377d7dbaabe5
CACHE_HASHES
}

for destination_file in "${DESTINATION_FILES[@]}"; do
  if [[ -s "$OUTPUT_DIR/$destination_file" ]]; then
    printf 'READY (preserved or copied): %s\n' "$destination_file" | tee -a "$LOG_FILE"
  else
    printf 'MISSING (build/generation may be required): %s\n' "$destination_file" | tee -a "$LOG_FILE"
  fi
done

progress 12 'Removing only known disposable build leftovers / กำลังล้างเฉพาะไฟล์ build เก่าที่ไม่จำเป็น'
for disposable_dir in "$PROJECT_DIR/.flatpak-builder" "$PROJECT_DIR/target"; do
  if [[ -d "$disposable_dir" && ! -L "$disposable_dir" ]]; then
    printf 'Removing obsolete build cache: %s\n' "$disposable_dir"
    rm -rf -- "$disposable_dir"
  fi
done
for disposable_file in "$PROJECT_DIR/Build-GU.sh" "$PROJECT_DIR/Build-GU.log" "$PROJECT_DIR/Install-GU.sh" "$PROJECT_DIR/Install-GU.log"; do
  if [[ -f "$disposable_file" || -L "$disposable_file" ]]; then
    printf 'Removing obsolete generated helper/log: %s\n' "$disposable_file"
    rm -f -- "$disposable_file"
  fi
done

progress 15 'Checking yt-dlp third-party license notices / กำลังตรวจไฟล์ประกาศใบอนุญาต yt-dlp'
mkdir -p "$PROJECT_DIR/assets"
YT_LICENSE="$PROJECT_DIR/assets/yt-dlp-THIRD_PARTY_LICENSES.txt"
YT_LICENSE_TMP="$TEMP_DIR/yt-dlp-THIRD_PARTY_LICENSES.txt"
YT_LICENSE_URL='https://raw.githubusercontent.com/yt-dlp/yt-dlp/2026.10.26/THIRD_PARTY_LICENSES.txt'
YT_LICENSE_SHA='472aefe951c7db35e1657c1d13fd337140511ed6f2b329205105ad441c5a02b7'
if [[ -f "$YT_LICENSE" ]] && printf '%s  %s\n' "$YT_LICENSE_SHA" "$YT_LICENSE" | sha256sum --check --status; then
  printf 'Reusing verified file: %s\n' "$YT_LICENSE"
else
  printf 'Downloading missing or invalid file: %s\n' "$YT_LICENSE"
  curl --fail --location --retry 3 --connect-timeout 20 --max-time 180 --output "$YT_LICENSE_TMP" "$YT_LICENSE_URL" \
    || fail 'Could not download yt-dlp license notices. / ดาวน์โหลดประกาศใบอนุญาต yt-dlp ไม่สำเร็จ'
  printf '%s  %s\n' "$YT_LICENSE_SHA" "$YT_LICENSE_TMP" | sha256sum --check --status \
    || fail 'The yt-dlp license file failed its SHA-256 check. / ไฟล์ใบอนุญาต yt-dlp ตรวจ SHA-256 ไม่ผ่าน'
  install -m 0644 "$YT_LICENSE_TMP" "$YT_LICENSE"
fi

progress 18 'Checking the embedded translation catalog / กำลังตรวจสอบไฟล์คำแปลของแอป'
python3 - "$PROJECT_DIR/assets/translations.json" <<'PY'
import json, sys
from pathlib import Path
p = Path(sys.argv[1])
if not p.exists():
    p.write_text(json.dumps({'en-US': {}, 'th': {}}, ensure_ascii=False, indent=2) + '\n', encoding='utf-8')
try:
    catalog = json.loads(p.read_text(encoding='utf-8'))
except (OSError, json.JSONDecodeError) as exc:
    raise SystemExit(f'Invalid translation catalog {p}: {exc}')
if not isinstance(catalog, dict):
    raise SystemExit(f'Translation catalog must be a JSON object: {p}')
print(f'Validated translation catalog: {p}')
PY

progress 20 'Generating third-party notices for vendored Rust crates / กำลังสร้างประกาศใบอนุญาตของ Rust crates'
python3 - "$PROJECT_DIR" <<'PY'
import os, re, sys
from pathlib import Path
root = Path(sys.argv[1])
assets = root / 'assets'
notices = assets / 'THIRD_PARTY_NOTICES.md'
ytdlp = assets / 'yt-dlp-THIRD_PARTY_LICENSES.txt'
lines = [
    '# Third-party notices',
    '',
    'Geng-Ultimate is licensed under GPL-3.0-or-later. FFmpeg is built with the LGPL-compatible configuration recorded in `packaging/ffmpeg-build-config.txt`; its source release and LGPL license are installed under `/app/share/licenses/io.github.gtzx26.GengUltimate/ffmpeg/`.',
    '',
    '## yt-dlp',
    '',
    'The bundled yt-dlp executable is version 2026.10.26. Its upstream third-party license notices are reproduced below from the tagged upstream file. yt-dlp itself is licensed under the Unlicense.',
    '',
    ytdlp.read_text(encoding='utf-8'),
    '',
    '## Vendored Rust crates',
    '',
    'The following crate license metadata and available license texts are taken from the vendored Cargo sources shipped with this project.',
]
vendor = root / 'vendor'
for crate_dir in sorted(p for p in vendor.iterdir() if p.is_dir()) if vendor.is_dir() else []:
    cargo = crate_dir / 'Cargo.toml'
    if not cargo.exists():
        continue
    text = cargo.read_text(encoding='utf-8', errors='replace')
    pkg = re.search(r'(?ms)^\[package\]\s*(.*?)(?=^\[|\Z)', text)
    if not pkg:
        continue
    block = pkg.group(1)
    def field(name):
        m = re.search(rf'(?m)^{re.escape(name)}\s*=\s*["\']([^"\']*)["\']', block)
        return m.group(1) if m else 'not specified'
    name, version, license = field('name'), field('version'), field('license')
    lines.extend(['', f'### {name} {version}', '', f'License: `{license}`.'])
    candidates = []
    for p in sorted(crate_dir.iterdir()):
        if p.is_file() and re.match(r'(?i)^(license|copying)(\.|$|[-_])', p.name):
            candidates.append(p)
    if candidates:
        for p in candidates:
            try:
                body = p.read_text(encoding='utf-8', errors='replace').strip()
            except OSError:
                continue
            lines.extend(['', f'#### {p.name}', '', '```text', body, '```'])
    else:
        lines.extend(['', 'No standalone LICENSE/COPYING file was found in the vendored crate directory; use the license expression declared in its `Cargo.toml`.'])
notices.write_text('\n'.join(lines).rstrip() + '\n', encoding='utf-8')
print(f'Wrote {notices}')
PY

progress 25 'Writing repaired Flatpak manifest / กำลังแก้ manifest'
python3 - "$PROJECT_DIR/packaging/flatpak.yml" <<'PY'
from pathlib import Path
import sys
p = Path(sys.argv[1])
s = p.read_text(encoding='utf-8')
donation_line = '      - install -Dm644 assets/donation-qr.png /app/share/geng-ultimate/donation-qr.png\n'
translation_line = '      - install -Dm644 assets/translations.json /app/share/geng-ultimate/translations.json\n'
if 'assets/translations.json' not in s:
    if donation_line not in s:
        raise SystemExit('Could not find the donation asset install line in flatpak.yml')
    s = s.replace(donation_line, donation_line + translation_line)
if 'assets/THIRD_PARTY_NOTICES.md' not in s:
    if translation_line not in s:
        raise SystemExit('Could not find the translation asset install line in flatpak.yml')
    s = s.replace(translation_line, translation_line + '      - install -Dm644 assets/THIRD_PARTY_NOTICES.md /app/share/geng-ultimate/THIRD_PARTY_NOTICES.md\n')
p.write_text(s, encoding='utf-8')
PY

progress 30 'Preparing the private build routine inside Geng_Installer.sh / กำลังเตรียมขั้นตอน build ภายใน Geng_Installer.sh'
BUILD_HELPER="$TEMP_DIR/build-inner.sh"
cat > "$BUILD_HELPER" <<'BUILD_SCRIPT'
#!/usr/bin/env bash
set -Eeuo pipefail
ROOT_DIR="${GENG_ULTIMATE_ROOT_DIR:-$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)}"
APP_ID='io.github.gtzx26.GengUltimate'
APP_BRANCH='stable'
RUNTIME_BRANCH='51'
ARCH="$(uname -m)"
FFMPEG_VERSION='9.0.2'
FFMPEG_FINGERPRINT='FCF986EA15E6E293A5644F10B4322F04D67658D8'
OUTPUT_FILE="$ROOT_DIR/Geng-Ultimate.flatpak"
OUTPUT_CHECKSUM="$OUTPUT_FILE.sha256"
OUTPUT_STAGING="$ROOT_DIR/.Geng-Ultimate.flatpak.new.$$"
CHECKSUM_STAGING="$OUTPUT_STAGING.sha256"
CACHE_DIR="${GENG_ULTIMATE_CACHE_DIR:-${XDG_CACHE_HOME:-$HOME/.cache}/geng-ultimate}"
SOURCE_CACHE="$CACHE_DIR/sources"
FFMPEG_STAGE="$ROOT_DIR/build/sources/ffmpeg-$FFMPEG_VERSION"
BUILD_DIR=''
GPG_HOME=''

say() { printf '\n==> %s\n' "$*"; }
die() { printf 'ERROR: %s\n' "$*" >&2; exit 1; }
cleanup() {
  [[ -z "$GPG_HOME" ]] || rm -rf -- "$GPG_HOME"
  [[ -z "$BUILD_DIR" ]] || rm -rf -- "$BUILD_DIR"
  rm -f -- "$OUTPUT_STAGING" "$CHECKSUM_STAGING"
}
trap cleanup EXIT

[[ "$EUID" -ne 0 ]] || die 'Run this build as a normal user, not with sudo.'
[[ "$ARCH" == 'x86_64' ]] || die "This build supports x86_64 only (found $ARCH)."
command -v apt-get >/dev/null 2>&1 || die 'Build tool auto-install currently supports APT systems only.'

have_build_tools() {
  command -v flatpak >/dev/null 2>&1 && command -v flatpak-builder >/dev/null 2>&1 && \
    command -v curl >/dev/null 2>&1 && command -v gpg >/dev/null 2>&1 && command -v sha256sum >/dev/null 2>&1
}
if ! have_build_tools; then
  command -v sudo >/dev/null 2>&1 || die 'sudo is required to install build tools.'
  sudo apt-get update
  sudo apt-get install -y flatpak flatpak-builder curl gnupg ca-certificates coreutils
fi
for cmd in flatpak flatpak-builder curl gpg sha256sum; do command -v "$cmd" >/dev/null 2>&1 || die "Missing required command after installation: $cmd"; done

mkdir -p "$SOURCE_CACHE" "$ROOT_DIR/build/sources"
fetch_pinned() {
  local name="$1" url="$2" expected="$3" source_file="${4:-}" cache_file="$SOURCE_CACHE/$1" temporary
  if [[ -n "$source_file" && -f "$source_file" ]] && printf '%s  %s\n' "$expected" "$source_file" | sha256sum --check --status; then
    install -m 0644 "$source_file" "$cache_file"
    printf 'Reusing verified source file: %s\n' "$source_file"
  elif [[ -f "$cache_file" ]] && printf '%s  %s\n' "$expected" "$cache_file" | sha256sum --check --status; then
    printf 'Reusing verified cache file: %s\n' "$cache_file"
  else
    printf 'Downloading missing or invalid file: %s\n' "$name"
    temporary="$(mktemp "$SOURCE_CACHE/.${name}.XXXXXX")"
    if ! curl --fail --location --retry 3 --retry-all-errors --connect-timeout 20 --max-time 900 --output "$temporary" "$url"; then
      rm -f -- "$temporary"; die "Download failed: $name"
    fi
    if ! printf '%s  %s\n' "$expected" "$temporary" | sha256sum --check --status; then
      rm -f -- "$temporary"; die "SHA-256 mismatch: $name"
    fi
    mv -f -- "$temporary" "$cache_file"
  fi
  printf '%s  %s\n' "$expected" "$cache_file" | sha256sum --check --status || die "Cached checksum failed: $cache_file"
}

say 'Checking local FFmpeg/yt-dlp sources first, then downloading only missing files.'
fetch_pinned "ffmpeg-$FFMPEG_VERSION.tar.xz" \
  "https://ffmpeg.org/releases/ffmpeg-$FFMPEG_VERSION.tar.xz" \
  '8c3850283eb25fa026482078a04051e0be17347b09ef81a0849bec15a96e002e' \
  "$FFMPEG_STAGE/ffmpeg-$FFMPEG_VERSION.tar.xz"
fetch_pinned "ffmpeg-$FFMPEG_VERSION.tar.xz.asc" \
  "https://ffmpeg.org/releases/ffmpeg-$FFMPEG_VERSION.tar.xz.asc" \
  'd617fd94ea354dadd2a8bb16243d37c44e1e9729b06b6ad58fe30bfb0fa943f2' \
  "$FFMPEG_STAGE/ffmpeg-$FFMPEG_VERSION.tar.xz.asc"
fetch_pinned 'ffmpeg-devel.asc' 'https://ffmpeg.org/ffmpeg-devel.asc' \
  '397b3becedcd5a98769967ff1ff8501ddc89f8368b8f766e4701377d7dbaabe5' \
  "$FFMPEG_STAGE/ffmpeg-devel.asc"
fetch_pinned 'yt-dlp_linux' \
  'https://github.com/yt-dlp/yt-dlp/releases/download/2026.10.26/yt-dlp_linux' \
  '767ba9dce7052aa196f8b12652f433d76de128ba168966fa84b6394d5e6c6795' \
  "$ROOT_DIR/build/sources/yt-dlp_linux"
install -D -m 0644 "$SOURCE_CACHE/yt-dlp_linux" "$ROOT_DIR/build/sources/yt-dlp_linux"
GPG_HOME="$(mktemp -d "$CACHE_DIR/gpg.XXXXXX")"
chmod 700 "$GPG_HOME"
ACTUAL_FINGERPRINT="$(gpg --batch --show-keys --with-colons "$SOURCE_CACHE/ffmpeg-devel.asc" | awk -F: '$1 == "fpr" {print $10; exit}')"
[[ "$ACTUAL_FINGERPRINT" == "$FFMPEG_FINGERPRINT" ]] || die 'FFmpeg signing key fingerprint mismatch.'
gpg --batch --homedir "$GPG_HOME" --import "$SOURCE_CACHE/ffmpeg-devel.asc" >/dev/null 2>&1
VERIFY_OUTPUT="$(gpg --batch --homedir "$GPG_HOME" --status-fd=1 --verify \
  "$SOURCE_CACHE/ffmpeg-$FFMPEG_VERSION.tar.xz.asc" "$SOURCE_CACHE/ffmpeg-$FFMPEG_VERSION.tar.xz" 2>&1)" \
  || { printf '%s\n' "$VERIFY_OUTPUT" >&2; die 'FFmpeg signature verification failed.'; }
printf '%s\n' "$VERIFY_OUTPUT" | grep -F "[GNUPG:] VALIDSIG $FFMPEG_FINGERPRINT " >/dev/null \
  || die 'FFmpeg signature is not from the pinned fingerprint.'

install -d "$FFMPEG_STAGE"
install -m 0644 "$SOURCE_CACHE/ffmpeg-$FFMPEG_VERSION.tar.xz" "$FFMPEG_STAGE/ffmpeg-$FFMPEG_VERSION.tar.xz"
install -m 0644 "$SOURCE_CACHE/ffmpeg-$FFMPEG_VERSION.tar.xz.asc" "$FFMPEG_STAGE/ffmpeg-$FFMPEG_VERSION.tar.xz.asc"
install -m 0644 "$SOURCE_CACHE/ffmpeg-devel.asc" "$FFMPEG_STAGE/ffmpeg-devel.asc"

say 'Adding Flathub and downloading GNOME Platform 51.'
flatpak --user remote-add --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
flatpak install --user --noninteractive --or-update flathub "org.gnome.Platform//$RUNTIME_BRANCH"

BUILD_DIR="$(mktemp -d "${TMPDIR:-/tmp}/geng-ultimate-build.XXXXXX")"
STAGE_DIR="$BUILD_DIR/source"
REPO_DIR="$BUILD_DIR/repo"
APP_BUILD_DIR="$BUILD_DIR/app-build"
mkdir -p "$STAGE_DIR/packaging" "$STAGE_DIR/build/sources/ffmpeg-$FFMPEG_VERSION"
cp -a "$ROOT_DIR/.cargo" "$ROOT_DIR/Cargo.toml" "$ROOT_DIR/Cargo.lock" "$ROOT_DIR/src" "$ROOT_DIR/assets" "$ROOT_DIR/vendor" "$STAGE_DIR/"
for f in flatpak.yml ffmpeg-build-config.txt io.github.gtzx26.GengUltimate.desktop io.github.gtzx26.GengUltimate.metainfo.xml; do
  cp -a "$ROOT_DIR/packaging/$f" "$STAGE_DIR/packaging/$f"
done
cp -a "$FFMPEG_STAGE/." "$STAGE_DIR/build/sources/ffmpeg-$FFMPEG_VERSION/"
install -m 0644 "$SOURCE_CACHE/yt-dlp_linux" "$STAGE_DIR/build/sources/yt-dlp_linux"
STAGED_MANIFEST="$STAGE_DIR/packaging/flatpak.yml"
python3 - "$STAGED_MANIFEST" <<'PY'
from pathlib import Path
import sys
p = Path(sys.argv[1])
s = p.read_text(encoding='utf-8')
old = '''      - type: file
        url: https://github.com/yt-dlp/yt-dlp/releases/download/2026.10.26/yt-dlp_linux
        sha256: 767ba9dce7052aa196f8b12652f433d76de128ba168966fa84b6394d5e6c6795
        dest-filename: yt-dlp_linux'''
new = '''      - type: file
        path: ../build/sources/yt-dlp_linux
        dest-filename: yt-dlp_linux'''
if old not in s:
    raise SystemExit('Could not replace yt-dlp remote source with the verified local copy in the staged manifest.')
p.write_text(s.replace(old, new, 1), encoding='utf-8')
PY
flatpak-builder --show-manifest "$STAGED_MANIFEST" >/dev/null

say 'Building the app in a clean temporary directory outside the project.'
flatpak-builder --arch="$ARCH" --force-clean --disable-rofiles-fuse --state-dir="$BUILD_DIR/state" --user \
  --install-deps-from=flathub --repo="$REPO_DIR" "$APP_BUILD_DIR" "$STAGED_MANIFEST"

say 'Running Flatpak smoke tests.'
flatpak-builder --state-dir="$BUILD_DIR/state" --run "$APP_BUILD_DIR" "$STAGED_MANIFEST" /bin/sh -ec '
  test -x /app/bin/geng-ultimate
  test -x /app/bin/yt-dlp
  test -x /app/bin/ffmpeg
  test -x /app/bin/ffprobe
  test -f /app/share/geng-ultimate/donation-qr.png
  test -f /app/share/geng-ultimate/THIRD_PARTY_NOTICES.md
  test -f /app/share/licenses/io.github.gtzx26.GengUltimate/ffmpeg/COPYING.LGPLv2.1
  /app/bin/yt-dlp --version | grep -Fx "2026.10.26"
  smoke_dir="$(mktemp -d)"
  trap "rm -rf \"$smoke_dir\"" EXIT
  /app/bin/ffmpeg -hide_banner -loglevel error -f lavfi -i "sine=frequency=880:duration=0.5" -c:a pcm_s16le "$smoke_dir/tone.wav"
  /app/bin/ffmpeg -hide_banner -loglevel error -i "$smoke_dir/tone.wav" -c:a aac "$smoke_dir/tone.m4a"
  /app/bin/ffprobe -v error -select_streams a:0 -show_entries stream=codec_name -of default=noprint_wrappers=1:nokey=1 "$smoke_dir/tone.m4a" | grep -Fx aac
'

say 'Creating the app bundle and a portable relative-path checksum.'
TEMP_BUNDLE="$BUILD_DIR/Geng-Ultimate.flatpak"
TEMP_SUM="$BUILD_DIR/Geng-Ultimate.flatpak.sha256"
flatpak build-bundle --arch="$ARCH" --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo \
  "$REPO_DIR" "$TEMP_BUNDLE" "$APP_ID" "$APP_BRANCH"
(cd "$BUILD_DIR" && sha256sum Geng-Ultimate.flatpak > Geng-Ultimate.flatpak.sha256)
install -m 0644 "$TEMP_BUNDLE" "$OUTPUT_STAGING"
install -m 0644 "$TEMP_SUM" "$CHECKSUM_STAGING"
mv -f -- "$OUTPUT_STAGING" "$OUTPUT_FILE"
mv -f -- "$CHECKSUM_STAGING" "$OUTPUT_CHECKSUM"
printf '\nBuild completed:\n  %s\n  %s\n' "$OUTPUT_FILE" "$OUTPUT_CHECKSUM"
BUILD_SCRIPT
chmod 700 "$BUILD_HELPER"

if [[ -s "$OUTPUT_DIR/User_Installer.sh" ]]; then
  progress 40 'Reusing existing User_Installer.sh / ใช้ User_Installer.sh ที่มีอยู่แล้วโดยไม่เขียนทับ'
else
progress 40 'Writing English/Thai user installer with preflight checks and GUI progress / กำลังสร้างตัวติดตั้งสำหรับผู้ใช้ภาษาอังกฤษและไทย'
cat > "$OUTPUT_DIR/User_Installer.sh" <<'INSTALL_SCRIPT'
#!/usr/bin/env bash
set -Eeuo pipefail
APP_ID='io.github.gtzx26.GengUltimate'
RUNTIME_ID='org.gnome.Platform'
RUNTIME_BRANCH='51'
APP_BUNDLE='Geng-Ultimate.flatpak'
APP_SUM='Geng-Ultimate.flatpak.sha256'
RUNTIME_BUNDLE='GNOME-Platform-51.flatpak'
RUNTIME_SUM='GNOME-Platform-51.flatpak.sha256'
SCRIPT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
LOG_FILE="$SCRIPT_DIR/User_Installer.log"
TEMP_DIR="$(mktemp -d "${TMPDIR:-/tmp}/geng-ultimate-install.XXXXXX")"
PROGRESS_FD=''
PROGRESS_PID=''
LANGUAGE_CODE='en'

# Prefer configured keyboard layouts (e.g. us,th); fall back to the desktop locale.
INPUT_LAYOUTS=''
if command -v gsettings >/dev/null 2>&1; then
  INPUT_LAYOUTS+=" $(gsettings get org.gnome.desktop.input-sources sources 2>/dev/null || true)"
fi
if command -v localectl >/dev/null 2>&1; then
  INPUT_LAYOUTS+=" $(localectl status 2>/dev/null || true)"
fi
if command -v setxkbmap >/dev/null 2>&1; then
  INPUT_LAYOUTS+=" $(setxkbmap -query 2>/dev/null || true)"
fi
if printf '%s' "$INPUT_LAYOUTS" | grep -Eqi '(^|[^[:alnum:]])th([^[:alnum:]]|$)' || [[ "${LANG:-}" == th_* ]]; then
  LANGUAGE_CODE='th'
fi

trn() {
  local key="$1"
  if [[ "$LANGUAGE_CODE" == th ]]; then
    case "$key" in
      title) printf '%s' 'ติดตั้ง Geng-Ultimate' ;;
      bad_arch) printf '%s' 'เครื่องคุณไม่ใช่ Linux x86_64 จึงไม่สามารถใช้งานโปรแกรมนี้ได้' ;;
      bad_apt) printf '%s' 'เครื่องคุณไม่รองรับ APT (Debian .deb) จึงไม่สามารถใช้งานโปรแกรมนี้ได้' ;;
      no_net) printf '%s' 'ขาดการเชื่อมต่ออินเทอร์เน็ต กรุณาตรวจสอบสถานะการเชื่อมต่ออินเทอร์เน็ตด้วย' ;;
      no_sudo) printf '%s' 'ไม่พบ sudo หรือยืนยันสิทธิ์ผู้ดูแลระบบไม่สำเร็จ กรุณาใช้บัญชีที่มีสิทธิ์ผู้ดูแลระบบ' ;;
      missing) printf '%s' 'ไฟล์ติดตั้งไม่ครบ กรุณาแตกไฟล์ ZIP ทั้งหมดไว้ในโฟลเดอร์เดียวกัน' ;;
      bad_sum) printf '%s' 'การตรวจสอบ checksum ไม่ผ่าน ไฟล์อาจเสียหาย กรุณาดาวน์โหลด ZIP ใหม่' ;;
      progress) printf '%s' 'กำลังดำเนินการติดตั้ง Geng-Ultimate' ;;
      prep) printf '%s' 'กำลังเตรียม Flatpak และหน้าต่างความคืบหน้า' ;;
      remote) printf '%s' 'กำลังเพิ่ม Flathub ให้บัญชีนี้' ;;
      runtime) printf '%s' 'กำลังติดตั้ง GNOME Platform 51' ;;
      runtime_exists) printf '%s' 'พบ GNOME Platform 51 อยู่แล้ว กำลังข้ามการติดตั้ง bundle' ;;
      app) printf '%s' 'กำลังติดตั้ง Geng-Ultimate' ;;
      verify) printf '%s' 'กำลังตรวจสอบการติดตั้ง' ;;
      launch) printf '%s' 'ติดตั้งเสร็จ กำลังเปิดแอป' ;;
      done) printf '%s' 'ติดตั้งเสร็จแล้ว กด Enter เพื่อปิดหน้าต่างนี้' ;;
      failed) printf '%s' 'การติดตั้งไม่สำเร็จ ดูรายละเอียดใน User_Installer.log' ;;
      *) printf '%s' "$key" ;;
    esac
  else
    case "$key" in
      title) printf '%s' 'Install Geng-Ultimate' ;;
      bad_arch) printf '%s' 'This is not Linux x86_64, so Geng-Ultimate cannot run on this computer.' ;;
      bad_apt) printf '%s' 'This computer does not support APT (Debian .deb), so Geng-Ultimate cannot be installed.' ;;
      no_net) printf '%s' 'No internet connection. Check your internet connection and try again.' ;;
      no_sudo) printf '%s' 'sudo is unavailable or administrator authentication failed. Use an administrator account.' ;;
      missing) printf '%s' 'Required installer files are missing. Extract the entire ZIP into one folder.' ;;
      bad_sum) printf '%s' 'Checksum verification failed. The files may be damaged; download the ZIP again.' ;;
      progress) printf '%s' 'Installing Geng-Ultimate' ;;
      prep) printf '%s' 'Preparing Flatpak and the progress window' ;;
      remote) printf '%s' 'Adding Flathub for this user' ;;
      runtime) printf '%s' 'Installing GNOME Platform 51' ;;
      runtime_exists) printf '%s' 'GNOME Platform 51 is already installed; skipping the runtime bundle.' ;;
      app) printf '%s' 'Installing Geng-Ultimate' ;;
      verify) printf '%s' 'Verifying the installation' ;;
      launch) printf '%s' 'Installation complete; launching the app' ;;
      done) printf '%s' 'Installation complete. Press Enter to close this window.' ;;
      failed) printf '%s' 'Installation failed. See User_Installer.log for details.' ;;
      *) printf '%s' "$key" ;;
    esac
  fi
}

show_error() {
  local message="$1"
  printf 'ERROR: %s\n' "$message" >&2
  if command -v zenity >/dev/null 2>&1 && [[ -n "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ]]; then
    zenity --error --title="$(trn title)" --text="$message" 2>/dev/null || true
  fi
}

pause_end() {
  if [[ -t 0 ]]; then
    read -r -p "$(trn done): " _ || true
  elif command -v zenity >/dev/null 2>&1 && [[ -n "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ]]; then
    zenity --info --title="$(trn title)" --text="$(trn done)" 2>/dev/null || true
  fi
}

stop_progress() {
  if [[ -n "$PROGRESS_FD" ]]; then
    { printf '# Finished\n100\n'; } >&3 || true
    exec 3>&- || true
    PROGRESS_FD=''
  fi
  if [[ -n "$PROGRESS_PID" ]]; then wait "$PROGRESS_PID" 2>/dev/null || true; PROGRESS_PID=''; fi
}

progress() {
  local percent="$1" message="$2"
  printf '[%3s%%] %s\n' "$percent" "$message"
  if [[ -n "$PROGRESS_FD" ]]; then
    { printf '# %s\n' "$message"; printf '%s\n' "$percent"; } >&3 || true
  fi
}

fail() {
  stop_progress
  show_error "$1"
  pause_end
  exit 1
}

check_internet() {
  if command -v curl >/dev/null 2>&1; then
    curl --fail --silent --show-error --location --connect-timeout 6 --max-time 12 \
      -o /dev/null 'https://dl.flathub.org/repo/flathub.flatpakrepo'
  elif command -v wget >/dev/null 2>&1; then
    wget --quiet --spider --timeout=10 'https://dl.flathub.org/repo/flathub.flatpakrepo'
  else
    timeout 8 bash -c ':</dev/tcp/dl.flathub.org/443' 2>/dev/null
  fi
}

# Required preflight checks run before installation operations.
if [[ "$(uname -s)" != 'Linux' || "$(uname -m)" != 'x86_64' ]]; then show_error "$(trn bad_arch)"; pause_end; exit 1; fi
if ! command -v apt-get >/dev/null 2>&1; then show_error "$(trn bad_apt)"; pause_end; exit 1; fi
if ! check_internet; then show_error "$(trn no_net)"; pause_end; exit 1; fi
if ! command -v sudo >/dev/null 2>&1 || ! sudo -v; then show_error "$(trn no_sudo)"; pause_end; exit 1; fi

[[ -f "$SCRIPT_DIR/$APP_BUNDLE" && -f "$SCRIPT_DIR/$APP_SUM" && -f "$SCRIPT_DIR/$RUNTIME_BUNDLE" && -f "$SCRIPT_DIR/$RUNTIME_SUM" ]] \
  || { show_error "$(trn missing)"; pause_end; exit 1; }
(cd "$SCRIPT_DIR" && sha256sum --check "$APP_SUM" >/dev/null 2>&1) \
  || { show_error "$(trn bad_sum)"; pause_end; exit 1; }
(cd "$SCRIPT_DIR" && sha256sum --check "$RUNTIME_SUM" >/dev/null 2>&1) \
  || { show_error "$(trn bad_sum)"; pause_end; exit 1; }

trap 'stop_progress; rm -rf -- "$TEMP_DIR"' EXIT
mkdir -p "$(dirname "$LOG_FILE")"
: > "$LOG_FILE"

# Install the GUI progress utility automatically if it is not already available.
if ! command -v flatpak >/dev/null 2>&1 || ! command -v zenity >/dev/null 2>&1; then
  printf '%s\n' "$(trn prep)"
  sudo -n apt-get update >>"$LOG_FILE" 2>&1 || fail "$(trn failed)"
  sudo -n apt-get install -y flatpak zenity curl ca-certificates >>"$LOG_FILE" 2>&1 || fail "$(trn failed)"
fi

if command -v zenity >/dev/null 2>&1 && [[ -n "${DISPLAY:-}${WAYLAND_DISPLAY:-}" ]]; then
  fifo="$TEMP_DIR/progress.fifo"
  mkfifo "$fifo"
  zenity --progress --title="$(trn title)" --text="$(trn progress)" --percentage=0 --width=520 --auto-close <"$fifo" >/dev/null 2>&1 &
  PROGRESS_PID=$!
  exec 3>"$fifo"
  PROGRESS_FD=3
  rm -f "$fifo"
fi

run_step() {
  local percent="$1" message="$2"
  shift 2
  progress "$percent" "$message"
  if "$@" >>"$LOG_FILE" 2>&1; then return 0; fi
  tail -n 25 "$LOG_FILE" >&2 || true
  fail "$(trn failed)"
}

run_step 15 "$(trn remote)" flatpak --user remote-add --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
if flatpak info --user "$RUNTIME_ID//$RUNTIME_BRANCH" >/dev/null 2>&1; then
  progress 35 "$(trn runtime_exists)"
else
  run_step 35 "$(trn runtime)" flatpak install --user --noninteractive --or-update --bundle "$SCRIPT_DIR/$RUNTIME_BUNDLE"
fi
# The runtime bundle contains GNOME Platform itself. Flathub supplies any base runtime dependencies.
run_step 55 "$(trn runtime)" flatpak install --user --noninteractive --or-update flathub "$RUNTIME_ID//$RUNTIME_BRANCH"
run_step 75 "$(trn app)" flatpak install --user --bundle --noninteractive --or-update "$SCRIPT_DIR/$APP_BUNDLE"
progress 90 "$(trn verify)"
flatpak info --user "$APP_ID" >>"$LOG_FILE" 2>&1 || fail "$(trn failed)"
progress 100 "$(trn launch)"
stop_progress
flatpak run "$APP_ID" || true
pause_end
INSTALL_SCRIPT
fi
chmod 755 "$OUTPUT_DIR/User_Installer.sh"

if [[ -s "$OUTPUT_DIR/README-INSTALL.txt" ]]; then
  progress 45 'Reusing existing README-INSTALL.txt / ใช้คู่มือที่มีอยู่แล้วโดยไม่เขียนทับ'
else
progress 45 'Writing installation instructions / กำลังสร้างคู่มือติดตั้ง'
cat > "$OUTPUT_DIR/README-INSTALL.txt" <<'README'
Geng-Ultimate installer

1. Extract Geng-Ultimate(Install).zip. All six files are placed together at the ZIP root.
2. Keep User_Installer.sh, Geng-Ultimate.flatpak, its SHA256 file, and the GNOME Platform runtime bundle together.
3. Double-click User_Installer.sh and choose Run/Run in Terminal if your file manager asks.
4. The installer checks Linux x86_64, APT, internet access, and administrator access before installing.
5. It asks sudo to authenticate through the operating system. The script does not save the password.

Requirements: Linux x86_64, APT (Debian/Ubuntu family), internet access, and an account allowed to use sudo.
The installer downloads any additional Flatpak runtime dependencies from Flathub.
README
fi

APP_BUNDLE_OUT="$OUTPUT_DIR/Geng-Ultimate.flatpak"
APP_SUM_OUT="$OUTPUT_DIR/Geng-Ultimate.flatpak.sha256"
RUNTIME_BUNDLE_OUT="$OUTPUT_DIR/GNOME-Platform-51.flatpak"
RUNTIME_SUM_OUT="$OUTPUT_DIR/GNOME-Platform-51.flatpak.sha256"
APP_BUNDLE_READY=0
RUNTIME_BUNDLE_READY=0

if [[ -s "$APP_BUNDLE_OUT" ]]; then
  if [[ ! -s "$APP_SUM_OUT" ]]; then
    (cd "$OUTPUT_DIR" && sha256sum Geng-Ultimate.flatpak > Geng-Ultimate.flatpak.sha256)
  fi
  (cd "$OUTPUT_DIR" && sha256sum --check Geng-Ultimate.flatpak.sha256) >>"$LOG_FILE" 2>&1 \
    || fail 'Existing Geng-Ultimate.flatpak does not match its checksum; refusing to overwrite either existing file.'
  APP_BUNDLE_READY=1
  progress 52 'Reusing verified app bundle and checksum / ใช้ app bundle และ checksum ที่ตรวจผ่านแล้ว'
elif [[ -s "$APP_SUM_OUT" ]]; then
  progress 52 'App bundle is missing; existing checksum will be preserved and checked against the newly built bundle.'
fi

if [[ -s "$RUNTIME_BUNDLE_OUT" ]]; then
  if [[ ! -s "$RUNTIME_SUM_OUT" ]]; then
    (cd "$OUTPUT_DIR" && sha256sum GNOME-Platform-51.flatpak > GNOME-Platform-51.flatpak.sha256)
  fi
  (cd "$OUTPUT_DIR" && sha256sum --check GNOME-Platform-51.flatpak.sha256) >>"$LOG_FILE" 2>&1 \
    || fail 'Existing GNOME Platform bundle does not match its checksum; refusing to overwrite either existing file.'
  RUNTIME_BUNDLE_READY=1
  progress 54 'Reusing verified GNOME Platform bundle and checksum / ใช้ runtime bundle และ checksum ที่ตรวจผ่านแล้ว'
elif [[ -s "$RUNTIME_SUM_OUT" ]]; then
  progress 54 'Runtime bundle is missing; existing checksum will be preserved and checked against the newly created bundle.'
fi

# Reuse a valid app bundle already produced inside the source project when the output copy is absent.
if ((APP_BUNDLE_READY == 0)) && [[ -s "$PROJECT_DIR/Geng-Ultimate.flatpak" && -s "$PROJECT_DIR/Geng-Ultimate.flatpak.sha256" ]] \
   && (cd "$PROJECT_DIR" && sha256sum --check Geng-Ultimate.flatpak.sha256 >/dev/null 2>&1); then
  install -m 0644 "$PROJECT_DIR/Geng-Ultimate.flatpak" "$APP_BUNDLE_OUT"
  if [[ ! -e "$APP_SUM_OUT" ]]; then install -m 0644 "$PROJECT_DIR/Geng-Ultimate.flatpak.sha256" "$APP_SUM_OUT"; fi
  (cd "$OUTPUT_DIR" && sha256sum --check Geng-Ultimate.flatpak.sha256) >>"$LOG_FILE" 2>&1 \
    || fail 'The reused project app bundle does not match the destination checksum.'
  APP_BUNDLE_READY=1
  progress 56 'Copied an already verified project app bundle; skipping the app build / คัดลอก bundle ที่ตรวจผ่านแล้ว จึงข้าม build'
fi

if ((APP_BUNDLE_READY == 0 || RUNTIME_BUNDLE_READY == 0)); then
  progress 58 'Configuring Flathub and ensuring GNOME Platform 51 for any missing bundle / กำลังเตรียม Flathub และ runtime ที่ยังขาด'
  flatpak --user remote-add --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo 2>&1 | tee -a "$LOG_FILE" \
    || fail 'Could not add Flathub. / เพิ่ม Flathub ไม่สำเร็จ'
  flatpak install --user --noninteractive --or-update flathub org.gnome.Platform//51 2>&1 | tee -a "$LOG_FILE" \
    || fail 'Could not download GNOME Platform 51. / ดาวน์โหลด GNOME Platform 51 ไม่สำเร็จ'
fi

if ((APP_BUNDLE_READY == 0)); then
  progress 62 'Building Geng-Ultimate.flatpak / กำลัง build Geng-Ultimate.flatpak'
  if ! GENG_ULTIMATE_ROOT_DIR="$PROJECT_DIR" bash "$BUILD_HELPER" 2>&1 | tee -a "$LOG_FILE"; then
    tail -n 40 "$LOG_FILE" >&2 || true
    fail 'Build failed. Review Geng_Installer.log and correct the reported error. / build ไม่สำเร็จ กรุณาดู Geng_Installer.log'
  fi
  [[ -s "$PROJECT_DIR/Geng-Ultimate.flatpak" && -s "$PROJECT_DIR/Geng-Ultimate.flatpak.sha256" ]] \
    || fail 'Build helper did not produce the app bundle and checksum.'
  (cd "$PROJECT_DIR" && sha256sum --check Geng-Ultimate.flatpak.sha256) >>"$LOG_FILE" 2>&1 \
    || fail 'The newly built project app bundle failed its checksum.'
  persist_verified_source_caches
  install -m 0644 "$PROJECT_DIR/Geng-Ultimate.flatpak" "$APP_BUNDLE_OUT"
  install -m 0644 "$PROJECT_DIR/Geng-Ultimate.flatpak.sha256" "$APP_SUM_OUT"
  (cd "$OUTPUT_DIR" && sha256sum --check Geng-Ultimate.flatpak.sha256) >>"$LOG_FILE" 2>&1 \
    || fail 'The destination app bundle failed checksum verification; existing files were left untouched.'
  APP_BUNDLE_READY=1
else
  progress 62 'App bundle already verified; skipping app build / app bundle ตรวจผ่านแล้ว จึงข้าม build'
fi

if ((RUNTIME_BUNDLE_READY == 0)); then
  progress 80 'Creating a GNOME Platform 51 runtime bundle / กำลังสร้างไฟล์ runtime bundle'
  USER_REPO="${XDG_DATA_HOME:-$HOME/.local/share}/flatpak/repo"
  RUNTIME_BUNDLE_TMP="$TEMP_DIR/GNOME-Platform-51.flatpak"
  [[ -d "$USER_REPO" ]] || fail "Could not find the per-user Flatpak repository: $USER_REPO"
  flatpak build-bundle --runtime --arch=x86_64 "$USER_REPO" "$RUNTIME_BUNDLE_TMP" org.gnome.Platform 51 \
    2>&1 | tee -a "$LOG_FILE" || fail 'Could not create the GNOME Platform runtime bundle. / สร้าง runtime bundle ไม่สำเร็จ'
  [[ -s "$RUNTIME_BUNDLE_TMP" ]] || fail 'The runtime bundle was not created.'
  if [[ ! -e "$RUNTIME_BUNDLE_OUT" ]]; then install -m 0644 "$RUNTIME_BUNDLE_TMP" "$RUNTIME_BUNDLE_OUT"; fi
  if [[ ! -e "$RUNTIME_SUM_OUT" ]]; then (cd "$OUTPUT_DIR" && sha256sum GNOME-Platform-51.flatpak > GNOME-Platform-51.flatpak.sha256); fi
  (cd "$OUTPUT_DIR" && sha256sum --check GNOME-Platform-51.flatpak.sha256) >>"$LOG_FILE" 2>&1 \
    || fail 'The destination runtime bundle failed checksum verification; existing files were left untouched.'
  RUNTIME_BUNDLE_READY=1
else
  progress 80 'Runtime bundle already verified; skipping bundle creation / runtime bundle ตรวจผ่านแล้ว จึงข้ามการสร้างใหม่'
fi

progress 85 'Checking project inputs, offline caches, and installer files / กำลังตรวจไฟล์ต้นทาง แคช และตัวติดตั้ง'
REQUIRED_PROJECT_FILES=(
  "$PROJECT_DIR/Cargo.toml"
  "$PROJECT_DIR/Cargo.lock"
  "$PROJECT_DIR/.cargo/config.toml"
  "$PROJECT_DIR/src/main.rs"
  "$PROJECT_DIR/src/i18n.rs"
  "$PROJECT_DIR/packaging/flatpak.yml"
  "$PROJECT_DIR/packaging/ffmpeg-build-config.txt"
  "$PROJECT_DIR/assets/app-icon.png"
  "$PROJECT_DIR/assets/donation-qr.png"
  "$PROJECT_DIR/assets/translations.json"
  "$PROJECT_DIR/assets/THIRD_PARTY_NOTICES.md"
  "$PROJECT_DIR/assets/yt-dlp-THIRD_PARTY_LICENSES.txt"
  "$OUTPUT_DIR/User_Installer.sh"
  "$OUTPUT_DIR/README-INSTALL.txt"
  "$APP_BUNDLE_OUT"
  "$APP_SUM_OUT"
  "$RUNTIME_BUNDLE_OUT"
  "$RUNTIME_SUM_OUT"
)
for required_path in "${REQUIRED_PROJECT_FILES[@]}"; do
  [[ -s "$required_path" ]] || fail "Required file is missing or empty: $required_path"
done
for destination_file in "${DESTINATION_FILES[@]}"; do
  [[ -f "$OUTPUT_DIR/$destination_file" && ! -L "$OUTPUT_DIR/$destination_file" ]] \
    || fail "Expected a regular, non-symlink destination file: $OUTPUT_DIR/$destination_file"
done
[[ ! -e "$PROJECT_DIR/Build-GU.sh" ]] || fail 'Unexpected standalone Build-GU.sh remains in the project; Geng_Installer.sh builds through its private embedded routine.'
[[ -d "$PROJECT_DIR/src" && -d "$PROJECT_DIR/vendor" ]] || fail 'Rust source or vendored dependencies are missing.'
printf '%s  %s\n' '472aefe951c7db35e1657c1d13fd337140511ed6f2b329205105ad441c5a02b7' "$PROJECT_DIR/assets/yt-dlp-THIRD_PARTY_LICENSES.txt" | sha256sum --check --status \
  || fail 'The yt-dlp third-party license notices failed SHA-256 verification.'
if ((APP_BUNDLE_READY == 0)); then
  for required_cache in \
    "$PROJECT_DIR/build/sources/yt-dlp_linux" \
    "$PROJECT_DIR/build/sources/ffmpeg-9.0.2/ffmpeg-9.0.2.tar.xz" \
    "$PROJECT_DIR/build/sources/ffmpeg-9.0.2/ffmpeg-9.0.2.tar.xz.asc" \
    "$PROJECT_DIR/build/sources/ffmpeg-9.0.2/ffmpeg-devel.asc"; do
    [[ -s "$required_cache" ]] || fail "Required verified cache for the app build is missing: $required_cache"
  done
  [[ -d "$PROJECT_DIR/build/sources/ffmpeg-9.0.2" ]] || fail 'FFmpeg offline source cache folder is missing.'
  printf '%s  %s\n' '767ba9dce7052aa196f8b12652f433d76de128ba168966fa84b6394d5e6c6795' "$PROJECT_DIR/build/sources/yt-dlp_linux" | sha256sum --check --status \
    || fail 'Cached yt-dlp executable failed SHA-256 verification.'
  printf '%s  %s\n' '8c3850283eb25fa026482078a04051e0be17347b09ef81a0849bec15a96e002e' "$PROJECT_DIR/build/sources/ffmpeg-9.0.2/ffmpeg-9.0.2.tar.xz" | sha256sum --check --status \
    || fail 'Cached FFmpeg source failed SHA-256 verification.'
  printf '%s  %s\n' 'd617fd94ea354dadd2a8bb16243d37c44e1e9729b06b6ad58fe30bfb0fa943f2' "$PROJECT_DIR/build/sources/ffmpeg-9.0.2/ffmpeg-9.0.2.tar.xz.asc" | sha256sum --check --status \
    || fail 'Cached FFmpeg signature failed SHA-256 verification.'
  printf '%s  %s\n' '397b3becedcd5a98769967ff1ff8501ddc89f8368b8f766e4701377d7dbaabe5' "$PROJECT_DIR/build/sources/ffmpeg-9.0.2/ffmpeg-devel.asc" | sha256sum --check --status \
    || fail 'Cached FFmpeg signing key failed SHA-256 verification.'
fi
(cd "$OUTPUT_DIR" && sha256sum --check Geng-Ultimate.flatpak.sha256) >>"$LOG_FILE" 2>&1 \
  || fail 'The destination Geng-Ultimate.flatpak checksum is invalid.'
(cd "$OUTPUT_DIR" && sha256sum --check GNOME-Platform-51.flatpak.sha256) >>"$LOG_FILE" 2>&1 \
  || fail 'The destination GNOME Platform runtime checksum is invalid.'
bash -n "$OUTPUT_DIR/User_Installer.sh" || fail 'User_Installer.sh has a Bash syntax error.'

progress 96 'Performing final structure and archive checks / กำลังตรวจโครงสร้างและ ZIP รอบสุดท้าย'
publish_flat_zip
unzip -tq "$ZIP_OUTPUT" >/dev/null || fail 'Final installer ZIP integrity check failed.'
python3 - "$ZIP_OUTPUT" <<'PY'
from zipfile import ZipFile
import sys
expected = {
    'User_Installer.sh', 'Geng-Ultimate.flatpak', 'Geng-Ultimate.flatpak.sha256',
    'GNOME-Platform-51.flatpak', 'GNOME-Platform-51.flatpak.sha256', 'README-INSTALL.txt',
}
with ZipFile(sys.argv[1]) as archive:
    actual = set(archive.namelist())
    if actual != expected:
        raise SystemExit(f'Final ZIP members differ. Missing={sorted(expected-actual)} Extra={sorted(actual-expected)}')
print('Final ZIP contains exactly the six required files at archive root.')
PY
find "$OUTPUT_DIR" -mindepth 1 -maxdepth 2 -printf '%y %P\n' | sort | tee -a "$LOG_FILE"
printf '\nFINAL PACKAGE CHECK: PASS\n  Source project: %s\n  Installer ZIP: %s\n  Legacy Geng-Ultimate_All: retained as source; not modified or deleted.\n' \
  "$SOURCE_PROJECT_DIR" "$ZIP_OUTPUT" | tee -a "$LOG_FILE"

progress 100 "Completed. Installer ZIP: $ZIP_OUTPUT"
stop_progress
printf '\nCompleted successfully.\nInstaller ZIP: %s\nLog: %s\n' \
  "$ZIP_OUTPUT" "$LOG_FILE"
pause_for_enter

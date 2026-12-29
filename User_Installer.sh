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
LOG_FILE="$SCRIPT_DIR/Install-GU.log"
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
      failed) printf '%s' 'การติดตั้งไม่สำเร็จ ดูรายละเอียดใน Install-GU.log' ;;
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
      failed) printf '%s' 'Installation failed. See Install-GU.log for details.' ;;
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

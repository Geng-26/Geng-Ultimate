#!/usr/bin/env bash
set -euo pipefail

ROOT_DIR="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
MANIFEST="$ROOT_DIR/packaging/flatpak.yml"
OUTPUT_FILE="$ROOT_DIR/Geng-Ultimate.flatpak"
APP_ID="io.github.gtzx26.GengUltimate"
ARCH="${GENG_ULTIMATE_ARCH:-$(flatpak --default-arch)}"
FFMPEG_VERSION="9.0.2"
FFMPEG_FINGERPRINT="FCF986EA15E6E293A5644F10B4322F04D67658D8"
CACHE_DIR="${GENG_ULTIMATE_CACHE_DIR:-${XDG_CACHE_HOME:-$HOME/.cache}/geng-ultimate/ffmpeg-$FFMPEG_VERSION}"
STAGE_DIR="$ROOT_DIR/build/sources/ffmpeg-$FFMPEG_VERSION"

if [[ "$ARCH" != "x86_64" ]]; then
  printf 'This Flatpak bundle currently packages x86_64 only; detected %s.\n' "$ARCH" >&2
  exit 2
fi
if [[ -e "$OUTPUT_FILE" ]]; then
  printf 'Refusing to overwrite existing artifact: %s\n' "$OUTPUT_FILE" >&2
  exit 2
fi
for tool in flatpak flatpak-builder curl sha256sum gpg; do
  command -v "$tool" >/dev/null || { printf 'Missing build tool: %s\n' "$tool" >&2; exit 2; }
done

fetch_pinned() {
  local name="$1" url="$2" expected="$3"
  local cache_file="$CACHE_DIR/$name"
  mkdir -p "$CACHE_DIR"
  if [[ ! -f "$cache_file" ]]; then
    local temporary
    temporary="$(mktemp "$CACHE_DIR/.${name}.XXXXXX")"
    curl --fail --location --retry 3 --retry-all-errors --connect-timeout 20 --max-time 600 --output "$temporary" "$url"
    printf '%s  %s\n' "$expected" "$temporary" | sha256sum --check --status || { rm -f "$temporary"; printf 'SHA-256 verification failed: %s\n' "$name" >&2; exit 1; }
    mv "$temporary" "$cache_file"
  fi
  printf '%s  %s\n' "$expected" "$cache_file" | sha256sum --check --status || { printf 'Cached source checksum failed: %s\n' "$name" >&2; exit 1; }
}

fetch_pinned "ffmpeg-$FFMPEG_VERSION.tar.xz" "https://ffmpeg.org/releases/ffmpeg-$FFMPEG_VERSION.tar.xz" "8c3850283eb25fa026482078a04051e0be17347b09ef81a0849bec15a96e002e"
fetch_pinned "ffmpeg-$FFMPEG_VERSION.tar.xz.asc" "https://ffmpeg.org/releases/ffmpeg-$FFMPEG_VERSION.tar.xz.asc" "d617fd94ea354dadd2a8bb16243d37c44e1e9729b06b6ad58fe30bfb0fa943f2"
fetch_pinned "ffmpeg-devel.asc" "https://ffmpeg.org/ffmpeg-devel.asc" "397b3becedcd5a98769967ff1ff8501ddc89f8368b8f766e4701377d7dbaabe5"

KEYRING="$ROOT_DIR/build/ffmpeg-gpg-$$"
mkdir -m 700 -p "$KEYRING"
trap 'rm -rf "$KEYRING"' EXIT
gpg --batch --show-keys --with-colons --fingerprint "$CACHE_DIR/ffmpeg-devel.asc" | awk -F: '$1 == "fpr" { print $10; exit }' | grep -Fx "$FFMPEG_FINGERPRINT" >/dev/null
gpg --batch --homedir "$KEYRING" --import "$CACHE_DIR/ffmpeg-devel.asc" >/dev/null 2>&1
VERIFY_OUTPUT="$(gpg --batch --homedir "$KEYRING" --status-fd=1 --verify "$CACHE_DIR/ffmpeg-$FFMPEG_VERSION.tar.xz.asc" "$CACHE_DIR/ffmpeg-$FFMPEG_VERSION.tar.xz" 2>&1)" || { printf '%s\n' "$VERIFY_OUTPUT" >&2; exit 1; }
printf '%s\n' "$VERIFY_OUTPUT" | grep -F "[GNUPG:] VALIDSIG $FFMPEG_FINGERPRINT " >/dev/null || { printf 'FFmpeg source signature did not match the pinned key.\n' >&2; exit 1; }

mkdir -p "$STAGE_DIR" "$ROOT_DIR/build/flatpak"
install -m 0644 "$CACHE_DIR/ffmpeg-$FFMPEG_VERSION.tar.xz" "$STAGE_DIR/ffmpeg-$FFMPEG_VERSION.tar.xz"
install -m 0644 "$CACHE_DIR/ffmpeg-$FFMPEG_VERSION.tar.xz.asc" "$STAGE_DIR/ffmpeg-$FFMPEG_VERSION.tar.xz.asc"
install -m 0644 "$CACHE_DIR/ffmpeg-devel.asc" "$STAGE_DIR/ffmpeg-devel.asc"
flatpak-builder --show-manifest "$MANIFEST" >/dev/null
flatpak --user remote-add --if-not-exists flathub https://dl.flathub.org/repo/flathub.flatpakrepo
BUILD_ID="$(date -u +%Y%m%dT%H%M%SZ)-$$"
BUILD_DIR="$ROOT_DIR/build/flatpak/$BUILD_ID"
REPO_DIR="$BUILD_DIR/repo"
APP_BUILD_DIR="$BUILD_DIR/app-build"
mkdir -p "$BUILD_DIR"
flatpak-builder --arch="$ARCH" --disable-rofiles-fuse --user --install-deps-from=flathub --repo="$REPO_DIR" "$APP_BUILD_DIR" "$MANIFEST"
flatpak-builder --run "$APP_BUILD_DIR" "$MANIFEST" /bin/sh -ec '
  test -x /app/bin/geng-ultimate
  test -x /app/bin/yt-dlp
  test -x /app/bin/ffmpeg
  test -x /app/bin/ffprobe
  test -f /app/share/geng-ultimate/donation-qr.png
  test -f /app/share/licenses/io.github.gtzx26.GengUltimate/ffmpeg/COPYING.LGPLv2.1
  /app/bin/yt-dlp --version | grep -Fx "2026.10.26"
  /app/bin/ffmpeg -hide_banner -version | head -n 1
  smoke_dir="$(mktemp -d)"
  trap "rm -rf \"$smoke_dir\"" EXIT
  /app/bin/ffmpeg -hide_banner -loglevel error -f lavfi -i "sine=frequency=880:duration=0.5" -c:a pcm_s16le "$smoke_dir/tone.wav"
  /app/bin/ffmpeg -hide_banner -loglevel error -i "$smoke_dir/tone.wav" -c:a aac "$smoke_dir/tone.m4a"
  /app/bin/ffprobe -v error -select_streams a:0 -show_entries stream=codec_name -of default=noprint_wrappers=1:nokey=1 "$smoke_dir/tone.m4a" | grep -Fx "aac"
  /app/bin/ffmpeg -hide_banner -loglevel error -f lavfi -i "testsrc=size=160x120:rate=8" -f lavfi -i "sine=frequency=440:sample_rate=44100" -t 1 -c:v mpeg4 -q:v 5 -c:a aac -shortest -movflags +faststart "$smoke_dir/test.mp4"
  /app/bin/ffprobe -v error -select_streams v:0 -show_entries stream=codec_name -of default=noprint_wrappers=1:nokey=1 "$smoke_dir/test.mp4" | grep -Fx "mpeg4"
  /app/bin/ffprobe -v error -select_streams a:0 -show_entries stream=codec_name -of default=noprint_wrappers=1:nokey=1 "$smoke_dir/test.mp4" | grep -Fx "aac"
'
flatpak build-bundle --arch="$ARCH" --runtime-repo=https://dl.flathub.org/repo/flathub.flatpakrepo "$REPO_DIR" "$OUTPUT_FILE" "$APP_ID" stable
sha256sum "$OUTPUT_FILE" > "$OUTPUT_FILE.sha256"
printf 'Built: %s\n' "$OUTPUT_FILE"

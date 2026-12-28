# Third-party notices

## yt-dlp 2026.10.26

Geng-Ultimate bundles the official x86_64 Linux standalone release binary. Its SHA-256 is pinned in `packaging/flatpak.yml`. The upstream project is licensed under the Unlicense and includes third-party license details in its release files. Source and release information: https://github.com/yt-dlp/yt-dlp/releases/tag/2026.10.26

## FFmpeg 9.0.2

FFmpeg is built from the unmodified upstream source archive using the configure options recorded in `packaging/ffmpeg-build-config.txt`. The source archive, detached signature, public signing key, and LGPLv2.1 license are installed inside the app under `/app/share/licenses/io.github.gtzx26.GengUltimate/ffmpeg/`. The build disables optional autodetection and GPL/nonfree integrations.

Upstream: https://ffmpeg.org/

## GTK 4 and GNOME Platform 51

The application uses GTK 4 and the GNOME Platform 51 runtime supplied by Flatpak/Flathub.

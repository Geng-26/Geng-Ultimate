use serde_json::Value;
use std::sync::OnceLock;

const CATALOGS: &str = include_str!("../assets/translations.json");
static CATALOG: OnceLock<Value> = OnceLock::new();

pub const LANGUAGES: &[(&str, &str)] = &[
    ("en-US", "🇺🇸 English (US)"),
    ("th", "🇹🇭 ไทย"),
    ("de", "🇩🇪 Deutsch"),
    ("fr", "🇫🇷 Français"),
    ("ga", "🇮🇪 Gaeilge (Ireland)"),
    ("nl", "🇳🇱 Nederlands"),
    ("sv", "🇸🇪 Svenska"),
    ("da", "🇩🇰 Dansk"),
    ("nb", "🇳🇴 Norsk"),
    ("cs", "🇨🇿 Čeština"),
    ("pl", "🇵🇱 Polski"),
    ("de-AT", "🇦🇹 Österreichisches Deutsch"),
    ("en-AU", "🇦🇺 English (Australia)"),
    ("en-GB", "🇬🇧 English (UK)"),
    ("es", "🇪🇸 Español"),
    ("de-CH", "🇨🇭 Schweizerdeutsch"),
    ("en-CA", "🇨🇦 English (Canada)"),
    ("fr-CA", "🇨🇦 Français (Canada)"),
    ("it", "🇮🇹 Italiano"),
    ("hi", "🇮🇳 हिन्दी"),
    ("id", "🇮🇩 Bahasa Indonesia"),
    ("pt", "🇵🇹 Português"),
    ("pt-BR", "🇧🇷 Português (Brasil)"),
    ("ja", "🇯🇵 日本語"),
    ("zh", "🇨🇳 中文 (普通话)"),
    ("ru", "🇷🇺 Русский"),
    ("tr", "🇹🇷 Türkçe"),
    ("uk", "🇺🇦 Українська"),
    ("ar", "🇸🇦 العربية"),
    ("ko", "🇰🇷 한국어"),
    ("vi", "🇻🇳 Tiếng Việt"),
    ("lo", "🇱🇦 ລາວ"),
    ("ms", "🇲🇾 Bahasa Melayu"),
    ("hmn", "🇱🇦 Hmoob (Hmong)"),
    ("ca", "🇦🇩 Català (Andorra)"),
    ("ar-SD", "🇸🇩 العربية (السودان)"),
    ("es-CU", "🇨🇺 Español (Cuba)"),
];

pub fn translate(language: &str, key: &str) -> String {
    if matches!(language, "th" | "en-US") {
        if let Some(value) = extra_translation(language, key) {
            return value.to_owned();
        }
    }

    let catalogs = CATALOG.get_or_init(|| {
        serde_json::from_str(CATALOGS).expect("embedded GST translation catalog is valid JSON")
    });
    if let Some(value) = menu_translation(language, key) {
        return value.to_owned();
    }
    if key == "home_title" {
        if let Some(value) = catalogs
            .get(language)
            .and_then(|locale| locale.get("welcome"))
            .and_then(Value::as_str)
        {
            return value.replace("Geng Settings Tools", "Geng-Ultimate");
        }
    }
    if key == "clean_junk_ram" {
        if let (Some(clean), Some(ram)) = (
            catalogs
                .get(language)
                .and_then(|locale| locale.get("clean_system"))
                .and_then(Value::as_str),
            catalogs
                .get(language)
                .and_then(|locale| locale.get("clear_ram"))
                .and_then(Value::as_str),
        ) {
            return format!("{clean} / {ram}");
        }
    }
    if key == "format_flac" {
        if let Some(audio) = catalogs
            .get(language)
            .and_then(|locale| locale.get("audio"))
            .and_then(Value::as_str)
        {
            let category = audio.strip_suffix(" M4A").unwrap_or(audio);
            return format!("{category} · FLAC");
        }
    }
    let direct = catalogs
        .get(language)
        .and_then(|locale| locale.get(key))
        .and_then(Value::as_str);
    if let Some(value) = direct {
        return value.to_owned();
    }
    if let Some(alias) = catalog_alias(key) {
        if let Some(value) = catalogs
            .get(language)
            .and_then(|locale| locale.get(alias))
            .and_then(Value::as_str)
        {
            return value.to_owned();
        }
    }
    extra_translation("en-US", key)
        .or_else(|| {
            catalogs
                .get("en-US")
                .and_then(|locale| locale.get(key))
                .and_then(Value::as_str)
        })
        .unwrap_or(key)
        .to_owned()
}

fn catalog_alias(key: &str) -> Option<&'static str> {
    Some(match key {
        "nav_linux" => "keyboard",
        "nav_url" | "url_title" => "download_media",
        "linux_title" => "keyboard_title",
        "shortcut_title" => "keyboard_title",
        "shortcut_help" => "custom_key_desc",
        "shortcut_grave" => "grave_title",
        "shortcut_custom" => "capture_key",
        "power_title" => "system_tools",
        "language_label" => "keyboard",
        "about_title" => "about",
        "system_tools_title" => "system_tools",
        "open_system_monitor" => "system_monitor",
        "clean_junk_ram" => "clear_ram",
        "disk_select_device" => "select_drive",
        "disk_refresh_devices" => "refresh",
        "recovery_source" => "source",
        "format_mp4" => "video",
        "format_m4a" => "audio",
        "start_download" => "download",
        "start_conversion" => "apply_now",
        "choose_source" => "source",
        "choose_folder" => "destination",
        "download_complete" => "backup_complete",
        "conversion_complete" | "recovery_finished" => "success",
        "status_failed" | "job_unexpected_stop" => "error",
        _ => return None,
    })
}

fn menu_translation(language: &str, key: &str) -> Option<&'static str> {
    let values = match language {
        "en-US" | "en-AU" | "en-GB" | "en-CA" => (
            "URL Downloader",
            "Convert Files",
            "HDD/SSD Health",
            "Data Recovery",
        ),
        "th" => ("ดูดคลิปจาก URL", "แปลงไฟล์", "เช็คสภาพ HDD/SSD", "กู้ข้อมูล"),
        "de" | "de-AT" | "de-CH" => (
            "URL-Downloader",
            "Dateien konvertieren",
            "HDD/SSD-Zustand",
            "Datenwiederherstellung",
        ),
        "fr" | "fr-CA" => (
            "Télécharger depuis une URL",
            "Convertir des fichiers",
            "État HDD/SSD",
            "Récupération de données",
        ),
        "ga" => (
            "Íoslódáil URL",
            "Tiontaigh comhaid",
            "Sláinte HDD/SSD",
            "Aisghabháil sonraí",
        ),
        "nl" => (
            "URL-downloader",
            "Bestanden converteren",
            "HDD/SSD-status",
            "Gegevensherstel",
        ),
        "sv" => (
            "URL-hämtare",
            "Konvertera filer",
            "HDD/SSD-status",
            "Dataåterställning",
        ),
        "da" => (
            "URL-downloader",
            "Konvertér filer",
            "HDD/SSD-status",
            "Datagendannelse",
        ),
        "nb" => (
            "URL-nedlaster",
            "Konverter filer",
            "HDD/SSD-status",
            "Datagjenoppretting",
        ),
        "cs" => (
            "Stahování z URL",
            "Převést soubory",
            "Stav HDD/SSD",
            "Obnova dat",
        ),
        "pl" => (
            "Pobieranie z URL",
            "Konwertuj pliki",
            "Stan HDD/SSD",
            "Odzyskiwanie danych",
        ),
        "es" | "es-CU" => (
            "Descargador de URL",
            "Convertir archivos",
            "Estado HDD/SSD",
            "Recuperación de datos",
        ),
        "it" => (
            "Download da URL",
            "Converti file",
            "Stato HDD/SSD",
            "Recupero dati",
        ),
        "hi" => (
            "URL डाउनलोडर",
            "फ़ाइलें बदलें",
            "HDD/SSD की स्थिति",
            "डेटा पुनर्प्राप्ति",
        ),
        "id" => (
            "Pengunduh URL",
            "Konversi File",
            "Kondisi HDD/SSD",
            "Pemulihan Data",
        ),
        "pt" | "pt-BR" => (
            "Baixar de URL",
            "Converter arquivos",
            "Estado do HDD/SSD",
            "Recuperação de dados",
        ),
        "ja" => (
            "URL ダウンローダー",
            "ファイル変換",
            "HDD/SSD の状態",
            "データ復元",
        ),
        "zh" | "zh-CN" => ("URL 下载器", "文件转换", "HDD/SSD 状态", "数据恢复"),
        "ru" => (
            "Загрузка по URL",
            "Преобразование файлов",
            "Состояние HDD/SSD",
            "Восстановление данных",
        ),
        "tr" => (
            "URL İndirici",
            "Dosyaları Dönüştür",
            "HDD/SSD Durumu",
            "Veri Kurtarma",
        ),
        "uk" => (
            "Завантаження з URL",
            "Перетворення файлів",
            "Стан HDD/SSD",
            "Відновлення даних",
        ),
        "ar" | "ar-SD" => (
            "التنزيل من URL",
            "تحويل الملفات",
            "حالة HDD/SSD",
            "استعادة البيانات",
        ),
        "ko" => ("URL 다운로드", "파일 변환", "HDD/SSD 상태", "데이터 복구"),
        "vi" => (
            "Tải xuống từ URL",
            "Chuyển đổi tệp",
            "Tình trạng HDD/SSD",
            "Khôi phục dữ liệu",
        ),
        "lo" => ("ດາວໂຫຼດຈາກ URL", "ແປງໄຟລ໌", "ສະຖານະ HDD/SSD", "ກູ້ຄືນຂໍ້ມູນ"),
        "ms" => (
            "Pemuat Turun URL",
            "Tukar Fail",
            "Keadaan HDD/SSD",
            "Pemulihan Data",
        ),
        "hmn" => (
            "Rub los ntawm URL",
            "Hloov ntaub ntawv",
            "HDD/SSD kev noj qab haus huv",
            "Rov qab tau cov ntaub ntawv",
        ),
        "ca" => (
            "Baixador d'URL",
            "Converteix fitxers",
            "Estat HDD/SSD",
            "Recuperació de dades",
        ),
        _ => return None,
    };
    match key {
        "nav_url" => Some(values.0),
        "nav_convert" => Some(values.1),
        "nav_disk_health" => Some(values.2),
        "nav_recovery" => Some(values.3),
        _ => None,
    }
}

fn extra_translation(language: &str, key: &str) -> Option<&'static str> {
    let thai = language == "th";
    Some(match (thai, key) {
        (true, "nav_linux") => "การตั้งค่า Linux",
        (false, "nav_linux") => "Linux Settings",
        (true, "nav_url") => "ดูดคลิปจาก URL",
        (false, "nav_url") => "URL Downloader",
        (true, "url_menu_toggle_hint") => "กด Ctrl+2 เพื่อแสดงหรือซ่อนเมนูดูดคลิปจาก URL",
        (false, "url_menu_toggle_hint") => "Press Ctrl+2 to show or hide URL Downloader.",
        (true, "nav_convert") => "แปลงไฟล์",
        (false, "nav_convert") => "Convert Files",
        (true, "linux_title") => "การตั้งค่า Linux",
        (false, "linux_title") => "Linux Settings",
        (true, "linux_intro") => "จัดการคีย์ลัดภาษา การปิดเครื่อง เครื่องมือระบบ และ Wine",
        (false, "linux_intro") => {
            "Manage system language shortcuts, shutdown scheduling, system tools, and Wine."
        }
        (true, "distro_detecting") => "กำลังตรวจสอบดิสโทร…",
        (false, "distro_detecting") => "Detecting distribution…",
        (true, "package_manager_detecting") => "กำลังตรวจสอบตัวจัดการแพ็กเกจ…",
        (false, "package_manager_detecting") => "Detecting package manager…",
        (true, "distro_label") => "ดิสโทร",
        (false, "distro_label") => "Distribution",
        (true, "package_manager_label") => "ตัวจัดการแพ็กเกจ",
        (false, "package_manager_label") => "Package manager",
        (true, "action_confirm") => "ยืนยันการทำงาน",
        (false, "action_confirm") => "Confirm action",
        (true, "action_running") => "กำลังทำงาน…",
        (false, "action_running") => "Working…",
        (true, "action_done") => "เสร็จแล้ว",
        (false, "action_done") => "Finished",
        (true, "action_failed") => "ทำงานไม่สำเร็จ",
        (false, "action_failed") => "The operation failed",
        (true, "action_unsupported") => "ยังไม่รองรับดิสโทรนี้",
        (false, "action_unsupported") => "This distribution is not supported yet.",
        (true, "shortcut_title") => "สลับภาษาของแป้นพิมพ์ Linux",
        (false, "shortcut_title") => "Linux keyboard language shortcut",
        (true, "shortcut_help") => "เปลี่ยนคีย์ลัดสลับแหล่งป้อนข้อมูลของระบบ ใช้ได้กับ GNOME และ Cinnamon และต้องตั้งค่าแป้นพิมพ์ไว้อย่างน้อย 2 ภาษา",
        (false, "shortcut_help") => "Change the system input-source shortcut. GNOME and Cinnamon are supported; configure at least two keyboard input sources first.",
        (true, "shortcut_status_manual") => "คีย์ลัดของระบบยังไม่ถูกเปลี่ยน",
        (false, "shortcut_status_manual") => "The system shortcut has not been changed.",
        (true, "shortcut_status_grave") => "คีย์ลัดปัจจุบัน: Grave Accent (~)",
        (false, "shortcut_status_grave") => "Current shortcut: Grave Accent (~)",
        (true, "shortcut_status_custom") => "คีย์ลัดปัจจุบัน",
        (false, "shortcut_status_custom") => "Current shortcut",
        (true, "shortcut_grave") => "สลับภาษาด้วยปุ่ม Grave Accent (~)",
        (false, "shortcut_grave") => "Switch language with Grave Accent (~)",
        (true, "shortcut_custom") => "สลับภาษาด้วยคีย์ลัด (กดคีย์เพื่อบันทึก)",
        (false, "shortcut_custom") => "Switch language with a shortcut (press keys to record)",
        (true, "shortcut_reset") => "กลับไปใช้แบบเดิม",
        (false, "shortcut_reset") => "Restore previous shortcut",
        (true, "shortcut_capture_title") => "บันทึกคีย์ลัดสลับภาษา",
        (false, "shortcut_capture_title") => "Record language shortcut",
        (true, "shortcut_capture_prompt") => "กดคีย์ลัดที่ต้องการ เช่น Ctrl+Alt+Space หรือ Ctrl+Shift+L",
        (false, "shortcut_capture_prompt") => "Press the shortcut you want, such as Ctrl+Alt+Space or Ctrl+Shift+L.",
        (true, "shortcut_capture_modifier_required") => "คีย์ลัดต้องมี Ctrl, Alt หรือ Super ร่วมกับปุ่มอื่น",
        (false, "shortcut_capture_modifier_required") => "Use Ctrl, Alt, or Super together with another key.",
        (true, "shortcut_already_default") => "คีย์ลัดเดิมไม่ได้ถูกเปลี่ยน",
        (false, "shortcut_already_default") => "The previous shortcut was not changed.",
        (true, "power_title") => "ปิดเครื่องและตั้งเวลา",
        (false, "power_title") => "Shutdown and schedule",
        (true, "shutdown_now") => "Shutdown Computer ด้วยปุ่ม ปิดเครื่อง",
        (false, "shutdown_now") => "Shut down computer now",
        (true, "shutdown_now_confirm") => "ระบบจะปิดทันที โปรดบันทึกงานก่อนดำเนินการ",
        (false, "shutdown_now_confirm") => "The computer will shut down now. Save your work before continuing.",
        (true, "shutdown_time_label") => "ตั้งเวลาเอง (HH:MM)",
        (false, "shutdown_time_label") => "Set a clock time (HH:MM)",
        (true, "schedule_at_time") => "ตั้งเวลาปิดเครื่อง",
        (false, "schedule_at_time") => "Schedule shutdown",
        (true, "shutdown_delay_label") => "ตั้งเวลาเป็น",
        (false, "shutdown_delay_label") => "Schedule after",
        (true, "minutes") => "นาที",
        (false, "minutes") => "minutes",
        (true, "hours") => "ชั่วโมง",
        (false, "hours") => "hours",
        (true, "schedule_after") => "ตั้งเวลาตามนาที/ชั่วโมง",
        (false, "schedule_after") => "Schedule by minutes/hours",
        (true, "shutdown_schedule_confirm") => "ยืนยันเวลาปิดเครื่อง:",
        (false, "shutdown_schedule_confirm") => "Confirm shutdown at:",
        (true, "invalid_shutdown_time") => "กรอกเวลาเป็น HH:MM เช่น 23:30",
        (false, "invalid_shutdown_time") => "Enter a time as HH:MM, for example 23:30.",
        (true, "cancel_shutdown") => "ยกเลิกการตั้งเวลาปิดเครื่อง",
        (false, "cancel_shutdown") => "Cancel scheduled shutdown",
        (true, "system_tools_title") => "เครื่องมือระบบ",
        (false, "system_tools_title") => "System tools",
        (true, "open_system_monitor") => "เปิดโปรแกรม System Monitor",
        (false, "open_system_monitor") => "Open System Monitor",
        (true, "clean_junk_ram") => "ล้างไฟล์ขยะ และ เคลียร์แรม",
        (false, "clean_junk_ram") => "Clean junk files and clear RAM cache",
        (true, "clean_junk_ram_confirm") => "จะลบไฟล์ในถังขยะและแคชภาพตัวอย่าง จากนั้นขอสิทธิ์ผู้ดูแลระบบเพื่อล้างแคชหน่วยความจำที่ระบบเรียกคืนได้ ซึ่งอาจทำให้เปิดไฟล์ช้าลงชั่วคราว",
        (false, "clean_junk_ram_confirm") => "This empties the trash and thumbnail cache, then asks for administrator access to drop reclaimable memory caches. File access may be slower while Linux rebuilds those caches.",
        (true, "install_wine") => "ติดตั้ง Wine เพื่อใช้โปรแกรมของ Windows",
        (false, "install_wine") => "Install Wine for Windows programs",
        (true, "wine_install_confirm") => "จะติดตั้งแพ็กเกจ Wine จากคลังของดิสโทร และอาจขอรหัสผ่านผู้ดูแลระบบ",
        (false, "wine_install_confirm") => "Wine will be installed from your distribution's repositories and may ask for administrator authentication.",
        (true, "open_windows_program") => "เปิดโปรแกรม Windows (.exe)",
        (false, "open_windows_program") => "Open Windows program (.exe)",
        (true, "url_title") => "ดูดคลิปจาก URL",
        (false, "url_title") => "URL Downloader",
        (true, "url_subtitle") => "วางลิงก์ เลือกรูปแบบ แล้วบันทึกลงเครื่อง",
        (false, "url_subtitle") => "Paste a link, choose a format, and save it to your device.",
        (true, "url_placeholder") => "วาง URL ที่รองรับ",
        (false, "url_placeholder") => "Paste a URL supported by yt-dlp",
        (true, "format_label") => "รูปแบบไฟล์",
        (false, "format_label") => "File format",
        (true, "format_mp4") => "วิดีโอ MP4 · คุณภาพดีที่สุด",
        (false, "format_mp4") => "Video MP4 · Best quality",
        (true, "format_m4a") => "เสียง AAC · M4A",
        (false, "format_m4a") => "Audio AAC · M4A",
        (true, "format_flac") => "เสียง FLAC · ไม่สูญเสียคุณภาพ",
        (false, "format_flac") => "Audio FLAC · Lossless",
        (true, "choose_folder") => "เลือกโฟลเดอร์",
        (false, "choose_folder") => "Choose folder",
        (true, "folder_none") => "ยังไม่ได้เลือกโฟลเดอร์",
        (false, "folder_none") => "No folder selected",
        (true, "source_none") => "ยังไม่ได้เลือกไฟล์",
        (false, "source_none") => "No source file selected",
        (true, "choose_source") => "เลือกไฟล์ต้นฉบับ",
        (false, "choose_source") => "Choose source file",
        (true, "start_download") => "เริ่มดาวน์โหลด",
        (false, "start_download") => "Start download",
        (true, "start_conversion") => "เริ่มแปลงไฟล์",
        (false, "start_conversion") => "Start conversion",
        (true, "cancel_job") => "ยกเลิก",
        (false, "cancel_job") => "Cancel",
        (true, "status_ready_download") => "เลือกโฟลเดอร์และกรอกลิงก์เพื่อเริ่มดาวน์โหลด",
        (false, "status_ready_download") => "Choose a folder and enter a link to begin.",
        (true, "status_ready_convert") => "เลือกไฟล์ต้นฉบับ รูปแบบ และโฟลเดอร์บันทึก",
        (false, "status_ready_convert") => "Choose a source file, output format, and save folder.",
        (true, "status_cancelling") => "กำลังยกเลิก…",
        (false, "status_cancelling") => "Cancelling…",
        (true, "history_path") => "ประวัติลิงก์ในเครื่อง: ~/Geng-Ultimate/URL_Link/URL.txt",
        (false, "history_path") => "Local link history: ~/Geng-Ultimate/URL_Link/URL.txt",
        (true, "download_error_url") => "กรุณากรอก URL ที่ขึ้นต้นด้วย http:// หรือ https://",
        (false, "download_error_url") => "Enter a URL starting with http:// or https://.",
        (true, "download_error_folder") => "กรุณาเลือกโฟลเดอร์ปลายทางก่อน",
        (false, "download_error_folder") => "Choose a destination folder first.",
        (true, "convert_error_file") => "กรุณาเลือกไฟล์ต้นฉบับ",
        (false, "convert_error_file") => "Choose a source file first.",
        (true, "convert_error_folder") => "กรุณาเลือกโฟลเดอร์ปลายทางก่อน",
        (false, "convert_error_folder") => "Choose an output folder first.",
        (true, "convert_error_ffmpeg") => "ไม่พบ FFmpeg ในแอป",
        (false, "convert_error_ffmpeg") => "FFmpeg is not available in this app.",
        (true, "home_title") => "ยินดีต้อนรับสู่ Geng-Ultimate",
        (false, "home_title") => "Welcome to Geng-Ultimate",
        (true, "home_desc_ultimate") => "เครื่องมือสำหรับตั้งค่า Linux ดาวน์โหลดสื่อจาก URL และแปลงไฟล์",
        (false, "home_desc_ultimate") => {
            "Linux settings, media downloads from URLs, and file conversion in one app."
        }
        (true, "convert_subtitle") => "เลือกไฟล์ต้นฉบับ รูปแบบ และโฟลเดอร์ปลายทาง",
        (false, "convert_subtitle") => "Choose a source file, output format, and save folder.",
        (true, "about_donate_title") => "สนับสนุนผู้พัฒนา",
        (false, "about_donate_title") => "Support the developer",
        (true, "about_stripe") => "Stripe Donate",
        (false, "about_stripe") => "Stripe Donate",
        (true, "about_bitcoin") => "Bitcoin (BTC)",
        (false, "about_bitcoin") => "Bitcoin (BTC)",
        (true, "language_label") => "ภาษาเมนู",
        (false, "language_label") => "Interface language",
        (true, "windows_program_filter") => "โปรแกรม Windows (*.exe)",
        (false, "windows_program_filter") => "Windows programs (*.exe)",
        (true, "select_button") => "เลือก",
        (false, "select_button") => "Select",
        (true, "download_complete") => "ดาวน์โหลดเสร็จแล้ว",
        (false, "download_complete") => "Download complete",
        (true, "conversion_complete") => "แปลงไฟล์เสร็จแล้ว",
        (false, "conversion_complete") => "Conversion complete",
        (true, "recovery_finished") => "สแกนกู้ข้อมูลเสร็จแล้ว",
        (false, "recovery_finished") => "Recovery scan complete",
        (true, "status_failed") => "ล้มเหลว",
        (false, "status_failed") => "Failed",
        (true, "status_cancelled") => "ยกเลิกแล้ว",
        (false, "status_cancelled") => "Cancelled",
        (true, "job_unexpected_stop") => "งานเบื้องหลังหยุดทำงานโดยไม่คาดคิด",
        (false, "job_unexpected_stop") => "The background task stopped unexpectedly.",
        (true, "nav_disk_health") => "เช็คสภาพ HDD/SSD",
        (false, "nav_disk_health") => "HDD/SSD Health",
        (true, "nav_recovery") => "กู้ข้อมูล",
        (false, "nav_recovery") => "Data Recovery",
        (true, "disk_health_subtitle") => "ดูข้อมูลอุปกรณ์และตรวจสอบ SMART พร้อมสแกนพื้นผิวไดรฟ์",
        (false, "disk_health_subtitle") => {
            "View drive details and SMART health, then scan the drive surface."
        }
        (true, "disk_select_device") => "เลือก HDD/SSD",
        (false, "disk_select_device") => "Select an HDD/SSD",
        (true, "disk_refresh_devices") => "รีเฟรชรายการไดรฟ์",
        (false, "disk_refresh_devices") => "Refresh drives",
        (true, "disk_info_title") => "ข้อมูลและสถานะ SMART",
        (false, "disk_info_title") => "Drive information and SMART status",
        (true, "disk_model") => "รุ่น",
        (false, "disk_model") => "Model",
        (true, "disk_type") => "ชนิดอุปกรณ์",
        (false, "disk_type") => "Drive type",
        (true, "disk_capacity") => "ความจุ",
        (false, "disk_capacity") => "Capacity",
        (true, "disk_serial") => "หมายเลขเครื่อง",
        (false, "disk_serial") => "Serial number",
        (true, "disk_firmware") => "เฟิร์มแวร์",
        (false, "disk_firmware") => "Firmware",
        (true, "disk_transport") => "การเชื่อมต่อ",
        (false, "disk_transport") => "Transport",
        (true, "disk_filesystem") => "ระบบไฟล์",
        (false, "disk_filesystem") => "Filesystem",
        (true, "disk_partition_table") => "ตารางพาร์ทิชัน",
        (false, "disk_partition_table") => "Partition table",
        (true, "disk_mountpoint") => "จุดเมานต์",
        (false, "disk_mountpoint") => "Mount point",
        (true, "disk_smart_health") => "ผล SMART",
        (false, "disk_smart_health") => "SMART health",
        (true, "disk_temperature") => "อุณหภูมิ",
        (false, "disk_temperature") => "Temperature",
        (true, "disk_power_on_hours") => "ชั่วโมงที่เปิดใช้งาน",
        (false, "disk_power_on_hours") => "Power-on hours",
        (true, "disk_power_cycles") => "จำนวนครั้งที่เปิดเครื่อง",
        (false, "disk_power_cycles") => "Power cycles",
        (true, "disk_reallocated_sectors") => "เซกเตอร์ที่ย้ายตำแหน่ง",
        (false, "disk_reallocated_sectors") => "Reallocated sectors",
        (true, "disk_pending_sectors") => "เซกเตอร์ที่รอตรวจสอบ",
        (false, "disk_pending_sectors") => "Pending sectors",
        (true, "disk_uncorrectable_sectors") => "เซกเตอร์ที่อ่านแก้ไขไม่ได้",
        (false, "disk_uncorrectable_sectors") => "Uncorrectable sectors",
        (true, "disk_read_smart") => "อ่านข้อมูล SMART",
        (false, "disk_read_smart") => "Read SMART data",
        (true, "disk_smart_short_test") => "เริ่มตรวจสอบ SMART แบบสั้น",
        (false, "disk_smart_short_test") => "Start SMART short test",
        (true, "disk_smart_test_confirm") => "ไดรฟ์จะเริ่มตรวจสอบตัวเองผ่าน SMART ผลตรวจจะพร้อมหลังจากอุปกรณ์ทำงานเสร็จ",
        (false, "disk_smart_test_confirm") => {
            "The drive will run its built-in SMART short self-test. Results are available after the drive finishes."
        }
        (true, "disk_install_tools") => "ติดตั้งเครื่องมือ SMART/สแกน/กู้ข้อมูล",
        (false, "disk_install_tools") => "Install SMART, scan, and recovery tools",
        (true, "disk_install_tools_confirm") => "ติดตั้ง smartmontools, e2fsprogs และ TestDisk/PhotoRec จากคลังแพ็กเกจของดิสโทร อาจต้องใช้สิทธิ์ผู้ดูแลระบบ",
        (false, "disk_install_tools_confirm") => {
            "Install smartmontools, e2fsprogs, and TestDisk/PhotoRec from your distribution's repositories. Administrator access may be required."
        }
        (true, "disk_idle") => "พร้อมทำงาน",
        (false, "disk_idle") => "Ready",
        (true, "disk_loading_devices") => "กำลังค้นหาไดรฟ์…",
        (false, "disk_loading_devices") => "Finding drives…",
        (true, "disk_devices_found") => "พบไดรฟ์",
        (false, "disk_devices_found") => "Drives found",
        (true, "disk_device_list_failed") => "อ่านรายการไดรฟ์ไม่สำเร็จ",
        (false, "disk_device_list_failed") => "Could not list drives",
        (true, "disk_no_device") => "กรุณาเลือกไดรฟ์ก่อน",
        (false, "disk_no_device") => "Select a drive first",
        (true, "disk_not_mounted") => "ไม่ได้เมานต์",
        (false, "disk_not_mounted") => "Not mounted",
        (true, "disk_smart_unavailable") => "อุปกรณ์นี้ไม่มีข้อมูล SMART",
        (false, "disk_smart_unavailable") => "SMART data is unavailable for this drive",
        (true, "disk_health_passed") => "ผ่าน",
        (false, "disk_health_passed") => "Passed",
        (true, "disk_health_failed") => "พบข้อผิดพลาด",
        (false, "disk_health_failed") => "Failure reported",
        (true, "disk_smart_read_complete") => "อ่านข้อมูล SMART เสร็จแล้ว",
        (false, "disk_smart_read_complete") => "SMART data loaded",
        (true, "disk_smart_read_failed") => "อ่านข้อมูล SMART ไม่สำเร็จ",
        (false, "disk_smart_read_failed") => "Could not read SMART data",
        (true, "disk_surface_title") => "สแกนพื้นผิวไดรฟ์",
        (false, "disk_surface_title") => "Drive surface scan",
        (true, "disk_surface_warning") => "สแกนแบบอ่านอย่างเดียวเท่านั้น ต้องยกเลิกเมานต์ไดรฟ์และพาร์ทิชันทั้งหมดก่อนเริ่ม การสแกนทั้งไดรฟ์อาจใช้เวลานาน",
        (false, "disk_surface_warning") => {
            "This is a read-only scan. Unmount the drive and all its partitions first. A full-drive scan can take a long time."
        }
        (true, "disk_start_scan") => "เริ่มสแกนพื้นผิว",
        (false, "disk_start_scan") => "Start surface scan",
        (true, "disk_good_blocks") => "ปกติ",
        (false, "disk_good_blocks") => "Good",
        (true, "disk_bad_blocks") => "เสียหาย",
        (false, "disk_bad_blocks") => "Damaged",
        (true, "disk_surface_confirm") => "จะอ่านทุกบล็อกของไดรฟ์ที่เลือกโดยไม่เขียนข้อมูล ตรวจสอบให้แน่ใจว่าเลือกไดรฟ์ถูกต้องและยกเลิกเมานต์แล้ว",
        (false, "disk_surface_confirm") => {
            "The selected drive will be read block by block without writing data. Confirm the correct drive is selected and unmounted."
        }
        (true, "disk_unmount_first") => "กรุณายกเลิกเมานต์ไดรฟ์และพาร์ทิชันทั้งหมดก่อนสแกน",
        (false, "disk_unmount_first") => "Unmount the drive and all its partitions before scanning",
        (true, "disk_scan_running") => "กำลังสแกนบล็อกแบบอ่านอย่างเดียว…",
        (false, "disk_scan_running") => "Scanning blocks in read-only mode…",
        (true, "disk_scan_clean") => "สแกนเสร็จแล้ว ไม่พบบล็อกเสีย",
        (false, "disk_scan_clean") => "Scan complete. No bad blocks found.",
        (true, "disk_scan_bad_found") => "จำนวนบล็อกเสีย",
        (false, "disk_scan_bad_found") => "Bad blocks found",
        (true, "disk_scan_failed") => "สแกนไม่สำเร็จ",
        (false, "disk_scan_failed") => "Surface scan failed",
        (true, "recovery_subtitle") => "สแกนหาไฟล์ที่ลบแล้วและบันทึกไฟล์ที่กู้ได้ลงไดรฟ์อื่น",
        (false, "recovery_subtitle") => {
            "Scan for deleted files and save recovered files to a different drive."
        }
        (true, "recovery_source") => "ไดรฟ์ต้นทาง",
        (false, "recovery_source") => "Source drive",
        (true, "recovery_choose_folder") => "เลือกโฟลเดอร์ปลายทาง",
        (false, "recovery_choose_folder") => "Choose destination folder",
        (true, "recovery_warning") => "ใช้ PhotoRec สแกนพื้นที่ว่าง เลือกโฟลเดอร์บนไดรฟ์อื่นเพื่อบันทึกไฟล์ เพราะการเขียนทับไดรฟ์ต้นทางอาจทำให้กู้ไฟล์ไม่ได้ ไฟล์ที่กู้ได้อาจไม่มีชื่อเดิม",
        (false, "recovery_warning") => {
            "PhotoRec scans free space. Choose a folder on another drive: writing to the source drive can overwrite files you are trying to recover. Recovered files may not keep their original names."
        }
        (true, "recovery_start") => "เริ่มกู้ข้อมูล",
        (false, "recovery_start") => "Start recovery",
        (true, "recovery_idle") => "เลือกไดรฟ์ต้นทางและโฟลเดอร์ปลายทาง",
        (false, "recovery_idle") => "Choose a source drive and destination folder",
        (true, "recovery_running") => "กำลังสแกนหาไฟล์…",
        (false, "recovery_running") => "Scanning for files…",
        (true, "recovery_start_confirm") => "เริ่มสแกนด้วย PhotoRec ไฟล์ที่กู้ได้จะถูกบันทึกในโฟลเดอร์ใหม่บนปลายทางที่เลือก",
        (false, "recovery_start_confirm") => {
            "Start a PhotoRec scan. Recovered files will be saved to a new folder in the selected destination."
        }
        (true, "recovery_extensions") => "ชนิดไฟล์/นามสกุลที่ต้องการกู้",
        (false, "recovery_extensions") => "File types/extensions to recover",
        (true, "recovery_extensions_hint") => "เช่น jpg, pdf, doc · เว้นว่างเพื่อกู้ทุกชนิด",
        (false, "recovery_extensions_hint") => "For example: jpg, pdf, doc · Leave blank for all types",
        (true, "recovery_extension_invalid") => "นามสกุลไฟล์ไม่ถูกต้อง",
        (false, "recovery_extension_invalid") => "Invalid file extension filter",
        (true, "recovery_search_title") => "ค้นหาไฟล์ที่กู้ได้",
        (false, "recovery_search_title") => "Search recovered files",
        (true, "recovery_name_prefix") => "ชื่อไฟล์/คำขึ้นต้น",
        (false, "recovery_name_prefix") => "Filename/prefix",
        (true, "recovery_name_prefix_hint") => "ชื่อเต็มหรืออักษรที่ขึ้นต้นชื่อไฟล์",
        (false, "recovery_name_prefix_hint") => "Full filename or starting characters",
        (true, "recovery_search_help") => "นามสกุลจะใช้จำกัดชนิดไฟล์ที่ PhotoRec กู้และกรองผลค้นหา ส่วนชื่อไฟล์จะกรองในโฟลเดอร์ปลายทางหลังสแกน PhotoRec อาจไม่สามารถคงชื่อไฟล์เดิมได้",
        (false, "recovery_search_help") => "Extensions limit the file types PhotoRec recovers and filter search results. The name filter searches the destination after recovery. PhotoRec may not preserve original filenames.",
        (true, "recovery_search_button") => "ค้นหาในโฟลเดอร์ปลายทาง",
        (false, "recovery_search_button") => "Search destination",
        (true, "recovery_search_pick_destination") => "เลือกโฟลเดอร์ปลายทางก่อนค้นหา",
        (false, "recovery_search_pick_destination") => "Choose a destination folder before searching",
        (true, "recovery_search_ready") => "พร้อมค้นหาในโฟลเดอร์ปลายทาง",
        (false, "recovery_search_ready") => "Ready to search the destination folder",
        (true, "recovery_search_running") => "กำลังค้นหาไฟล์…",
        (false, "recovery_search_running") => "Searching files…",
        (true, "recovery_search_found") => "พบไฟล์ที่ตรงกัน",
        (false, "recovery_search_found") => "Matching files found",
        (true, "recovery_search_no_matches") => "ไม่พบไฟล์ที่ตรงกัน",
        (false, "recovery_search_no_matches") => "No matching files found",
        (true, "recovery_search_limit") => "แสดง 500 รายการแรก",
        (false, "recovery_search_limit") => "Showing the first 500 results",
        (true, "recovery_search_failed") => "ค้นหาไม่สำเร็จ",
        (false, "recovery_search_failed") => "File search failed",
        (true, "recovery_same_disk") => "เลือกปลายทางที่อยู่บนไดรฟ์คนละตัวกับต้นทาง",
        (false, "recovery_same_disk") => "Choose a destination on a different physical drive",
        (true, "recovery_destination_check_failed") => "ตรวจสอบไดรฟ์ปลายทางไม่สำเร็จ",
        (false, "recovery_destination_check_failed") => "Could not verify the destination drive",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::{translate, LANGUAGES};

    #[test]
    fn has_37_supported_language_choices() {
        assert_eq!(LANGUAGES.len(), 37);
        let mut unique = LANGUAGES.iter().map(|(code, _)| *code).collect::<Vec<_>>();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), LANGUAGES.len());
    }

    #[test]
    fn new_navigation_labels_are_localized() {
        assert_eq!(translate("th", "nav_url"), "ดูดคลิปจาก URL");
        assert_eq!(translate("de", "nav_url"), "URL-Downloader");
        assert_eq!(translate("de", "nav_disk_health"), "HDD/SSD-Zustand");
        assert_eq!(translate("ja", "nav_recovery"), "データ復元");
        assert_eq!(
            translate("th", "recovery_search_button"),
            "ค้นหาในโฟลเดอร์ปลายทาง"
        );
        assert_eq!(
            translate("de", "recovery_search_button"),
            "Search destination"
        );
    }
}

mod admin_auth;
mod i18n;
mod jobs;
mod linux;
mod storage;

use gtk::glib;
use gtk::prelude::*;
use gtk4 as gtk;
use jobs::{ConversionPreset, DownloadFormat, JobControl, JobEvent};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::mpsc::{self, TryRecvError};
use std::thread;
use std::time::{Duration, Instant};

const APP_ID: &str = "io.github.gtzx26.GengUltimate";
const APP_NAME: &str = "Geng-Ultimate";

type TextBindings = Rc<RefCell<Vec<(String, Rc<dyn Fn(&str)>)>>>;

#[derive(Default)]
struct Activity {
    running: Cell<bool>,
    control: RefCell<Option<JobControl>>,
    start_buttons: RefCell<Vec<gtk::Button>>,
}

#[derive(Clone, Debug)]
enum LanguageShortcut {
    Manual,
    Grave,
    Custom(String),
}

fn main() -> glib::ExitCode {
    if std::env::args().any(|argument| argument == "--askpass") {
        return glib::ExitCode::from(admin_auth::askpass_main());
    }
    let application = gtk::Application::builder().application_id(APP_ID).build();
    application.connect_activate(build_ui);
    application.run()
}

fn build_ui(application: &gtk::Application) {
    install_style();
    let language = Rc::new(RefCell::new(load_language()));
    let language_shortcut = Rc::new(RefCell::new(load_language_shortcut()));
    let bindings: TextBindings = Rc::new(RefCell::new(Vec::new()));
    let activity = Rc::new(Activity::default());

    let window = gtk::ApplicationWindow::builder()
        .application(application)
        .title(APP_NAME)
        .default_width(1120)
        .default_height(780)
        .build();
    window.set_size_request(820, 600);
    window.add_css_class("app-window");

    let main = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    window.set_child(Some(&main));

    let sidebar = gtk::Box::new(gtk::Orientation::Vertical, 10);
    sidebar.set_size_request(235, -1);
    sidebar.add_css_class("sidebar");
    main.append(&sidebar);

    let brand = gtk::Box::new(gtk::Orientation::Horizontal, 10);
    brand.set_margin_top(16);
    brand.set_margin_bottom(8);
    brand.set_margin_start(16);
    brand.set_margin_end(12);
    let logo = gtk::Image::from_file(resource_path("app-icon.png"));
    logo.set_pixel_size(38);
    brand.append(&logo);
    let brand_title = gtk::Label::new(Some(APP_NAME));
    brand_title.add_css_class("brand-title");
    brand_title.set_halign(gtk::Align::Start);
    brand.append(&brand_title);
    sidebar.append(&brand);

    let language_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    language_row.set_margin_start(14);
    language_row.set_margin_end(14);
    let language_icon = gtk::Label::new(Some("🌐"));
    language_icon.set_tooltip_text(Some(&i18n::translate(&language.borrow(), "language_label")));
    language_row.append(&language_icon);
    bind_tooltip(
        language_icon.upcast_ref::<gtk::Widget>(),
        "language_label",
        &language,
        &bindings,
    );
    let language_select = gtk::ComboBoxText::new();
    for (code, display) in i18n::LANGUAGES {
        language_select.append(Some(code), display);
    }
    language_select.set_active_id(Some(language.borrow().as_str()));
    language_select.set_hexpand(true);
    language_select.add_css_class("language-select");
    language_row.append(&language_select);
    sidebar.append(&language_row);

    let nav_label = localized_label("navigation", &language, &bindings);
    nav_label.add_css_class("nav-heading");
    nav_label.set_halign(gtk::Align::Start);
    nav_label.set_margin_top(8);
    nav_label.set_margin_start(18);
    nav_label.set_margin_bottom(0);
    sidebar.append(&nav_label);
    bind_tooltip(
        nav_label.upcast_ref::<gtk::Widget>(),
        "url_menu_toggle_hint",
        &language,
        &bindings,
    );

    let stack = gtk::Stack::new();
    stack.set_transition_type(gtk::StackTransitionType::Crossfade);
    stack.set_transition_duration(130);
    stack.set_hexpand(true);
    stack.set_vexpand(true);
    stack.add_css_class("content-area");
    main.append(&stack);

    let home_page = build_home_page(&language, &bindings);
    stack.add_named(&home_page, Some("home"));

    let distro = Rc::new(RefCell::new(None::<linux::Distribution>));
    let system_busy = Rc::new(Cell::new(false));
    let settings_page = build_linux_page(
        &window,
        &language,
        &bindings,
        &language_shortcut,
        &distro,
        &system_busy,
    );
    stack.add_named(&settings_page, Some("linux"));

    let (url_page, download_button, download_cancel, download_status, download_progress) =
        build_url_page(&window, &language, &bindings, &activity);
    stack.add_named(&url_page, Some("url"));

    let presets = jobs::discover_conversion_presets();
    let (
        convert_page,
        conversion_button,
        conversion_cancel,
        conversion_status,
        conversion_progress,
    ) = build_convert_page(&window, &language, &bindings, &activity, &presets);
    stack.add_named(&convert_page, Some("convert"));

    let (disk_page, disk_scan_button, disk_scan_cancel, disk_scan_status, disk_scan_progress) =
        build_disk_health_page(&window, &language, &bindings, &activity, &system_busy);
    stack.add_named(&disk_page, Some("disk-health"));

    let (recovery_page, recovery_button, recovery_cancel, recovery_status, recovery_progress) =
        build_recovery_page(&window, &language, &bindings, &activity);
    stack.add_named(&recovery_page, Some("recovery"));

    let nav_box = gtk::Box::new(gtk::Orientation::Vertical, 3);
    nav_box.set_margin_start(8);
    nav_box.set_margin_end(8);
    nav_box.set_vexpand(true);
    sidebar.append(&nav_box);
    let nav_buttons = [
        ("home", "about", "ⓘ"),
        ("linux", "nav_linux", "⚙"),
        ("url", "nav_url", "⇩"),
        ("convert", "nav_convert", "⇄"),
        ("disk-health", "nav_disk_health", "◉"),
        ("recovery", "nav_recovery", "↩"),
    ];
    let mut first_nav: Option<gtk::ToggleButton> = None;
    let url_nav_button = Rc::new(RefCell::new(None::<gtk::ToggleButton>));
    for (page_name, key, symbol) in nav_buttons {
        let title = i18n::translate(&language.borrow(), key);
        let button = gtk::ToggleButton::with_label(&format!("{symbol}   {title}"));
        button.set_halign(gtk::Align::Fill);
        button.add_css_class("nav-button");
        bind_toggle_button(&button, key, &language, &bindings, Some(symbol));
        if page_name == "url" {
            button.set_visible(false);
            *url_nav_button.borrow_mut() = Some(button.clone());
        }
        if let Some(first) = first_nav.as_ref() {
            button.set_group(Some(first));
        } else {
            first_nav = Some(button.clone());
            button.set_active(true);
        }
        let stack_for_click = stack.clone();
        let page_name = page_name.to_owned();
        button.connect_clicked(move |_| stack_for_click.set_visible_child_name(&page_name));
        nav_box.append(&button);
    }

    let url_menu_key_controller = gtk::EventControllerKey::new();
    url_menu_key_controller.set_propagation_phase(gtk::PropagationPhase::Capture);
    let url_menu_shortcut_down = Rc::new(Cell::new(false));
    let url_button = url_nav_button
        .borrow()
        .as_ref()
        .expect("URL navigation button was created")
        .clone();
    let home_button = first_nav
        .as_ref()
        .expect("Home navigation button was created")
        .clone();
    url_menu_key_controller.connect_key_pressed({
        let url_menu_shortcut_down = url_menu_shortcut_down.clone();
        let stack = stack.clone();
        move |_, key, _, state| {
            if !is_url_menu_toggle_shortcut(key, state) {
                return glib::Propagation::Proceed;
            }
            if url_menu_shortcut_down.replace(true) {
                return glib::Propagation::Stop;
            }

            let show_url_menu = !url_button.is_visible();
            if !show_url_menu && stack.visible_child_name().as_deref() == Some("url") {
                stack.set_visible_child_name("home");
                home_button.set_active(true);
            }
            url_button.set_visible(show_url_menu);
            glib::Propagation::Stop
        }
    });
    url_menu_key_controller.connect_key_released({
        let url_menu_shortcut_down = url_menu_shortcut_down.clone();
        move |_, key, _, _| {
            if matches!(key, gtk::gdk::Key::_2 | gtk::gdk::Key::KP_2) {
                url_menu_shortcut_down.set(false);
            }
        }
    });
    window.add_controller(url_menu_key_controller);

    let footer = gtk::Label::new(Some("Geng-Ultimate"));
    footer.add_css_class("sidebar-footer");
    footer.set_halign(gtk::Align::Start);
    footer.set_margin_start(16);
    footer.set_margin_bottom(14);
    sidebar.append(&footer);

    language_select.connect_changed({
        let language = language.clone();
        let bindings = bindings.clone();
        move |selector| {
            if let Some(code) = selector.active_id() {
                let code = code.to_string();
                *language.borrow_mut() = code.clone();
                save_language(&code);
                for (key, setter) in bindings.borrow().iter() {
                    let value = i18n::translate(&code, key);
                    setter(&value);
                }
            }
        }
    });

    let mut all_start_buttons = vec![download_button.clone()];
    if !presets.is_empty() {
        all_start_buttons.push(conversion_button.clone());
    }
    all_start_buttons.push(disk_scan_button.clone());
    all_start_buttons.push(recovery_button.clone());
    *activity.start_buttons.borrow_mut() = all_start_buttons;
    connect_job_buttons(
        &activity,
        &download_button,
        &download_cancel,
        &download_status,
        &download_progress,
        &language,
    );
    connect_job_buttons(
        &activity,
        &conversion_button,
        &conversion_cancel,
        &conversion_status,
        &conversion_progress,
        &language,
    );
    connect_job_buttons(
        &activity,
        &disk_scan_button,
        &disk_scan_cancel,
        &disk_scan_status,
        &disk_scan_progress,
        &language,
    );
    connect_job_buttons(
        &activity,
        &recovery_button,
        &recovery_cancel,
        &recovery_status,
        &recovery_progress,
        &language,
    );
    window.connect_close_request({
        let activity = activity.clone();
        move |_| {
            if let Some(control) = activity.control.borrow().as_ref() {
                control.cancel();
            }
            glib::Propagation::Proceed
        }
    });

    window.present();
}

fn install_style() {
    let provider = gtk::CssProvider::new();
    provider.load_from_data(
        "
        window.app-window { background: #0d1117; color: #c9d1d9; }
        label { color: #c9d1d9; }
        .sidebar { background: #161b22; border-right: 1px solid #21262d; }
        .brand-title { font-size: 16px; font-weight: 700; color: #e6edf3; }
        .nav-heading { color: #6e7681; font-size: 10px; font-weight: 700; letter-spacing: 1.4px; }
        .sidebar-footer { color: #484f58; font-size: 11px; }
        .language-select, entry, dropdown { background: #21262d; color: #c9d1d9; border: 1px solid #30363d; border-radius: 6px; padding: 5px 8px; }
        .nav-button { min-height: 38px; padding: 2px 10px; text-align: left; color: #8b949e; background: transparent; border: 0; border-radius: 6px; }
        .nav-button:hover { background: #1c2128; color: #c9d1d9; }
        .nav-button:checked { background: #1f6feb22; color: #58a6ff; border-left: 3px solid #58a6ff; }
        .content-area { background: #0d1117; }
        .page-title { color: #e6edf3; font-size: 21px; font-weight: 700; }
        .page-subtitle { color: #8b949e; font-size: 13px; }
        .card { background: #161b22; border: 1px solid #21262d; border-radius: 10px; padding: 16px; }
        .card-title { color: #e6edf3; font-size: 14px; font-weight: 700; }
        .muted { color: #8b949e; font-size: 12px; }
        button.action { background: #1f6feb; color: white; border: 0; border-radius: 6px; padding: 7px 14px; font-weight: 600; }
        button.action:hover { background: #388bfd; }
        button.secondary { background: #21262d; color: #c9d1d9; border: 1px solid #30363d; border-radius: 6px; padding: 7px 14px; }
        button.secondary:hover { background: #30363d; }
        progressbar trough { min-height: 8px; background: #161b22; border-radius: 4px; }
        progressbar progress { min-height: 8px; background: #1f6feb; border-radius: 4px; }
        picture.qr { background: white; border-radius: 8px; padding: 4px; }
        "
    );
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

fn build_home_page(language: &Rc<RefCell<String>>, bindings: &TextBindings) -> gtk::ScrolledWindow {
    build_about_page(language, bindings)
}

fn is_url_menu_toggle_shortcut(key: gtk::gdk::Key, state: gtk::gdk::ModifierType) -> bool {
    let relevant_modifiers = state
        & (gtk::gdk::ModifierType::CONTROL_MASK
            | gtk::gdk::ModifierType::ALT_MASK
            | gtk::gdk::ModifierType::SHIFT_MASK
            | gtk::gdk::ModifierType::SUPER_MASK
            | gtk::gdk::ModifierType::META_MASK);
    matches!(key, gtk::gdk::Key::_2 | gtk::gdk::Key::KP_2)
        && relevant_modifiers == gtk::gdk::ModifierType::CONTROL_MASK
}

fn build_linux_page(
    window: &gtk::ApplicationWindow,
    language: &Rc<RefCell<String>>,
    bindings: &TextBindings,
    shortcut_mode: &Rc<RefCell<LanguageShortcut>>,
    distro: &Rc<RefCell<Option<linux::Distribution>>>,
    busy: &Rc<Cell<bool>>,
) -> gtk::ScrolledWindow {
    let (scroll, body) = make_page("linux_title", "linux_intro", language, bindings);

    let distro_card = card_box();
    let distro_label = localized_label("distro_detecting", language, bindings);
    distro_label.add_css_class("card-title");
    distro_label.set_halign(gtk::Align::Start);
    distro_card.append(&distro_label);
    let manager_label = localized_label("package_manager_detecting", language, bindings);
    manager_label.add_css_class("muted");
    manager_label.set_halign(gtk::Align::Start);
    distro_card.append(&manager_label);
    bind_distribution_labels(&distro_label, &manager_label, distro, language, bindings);
    body.append(&distro_card);
    let action_status = gtk::Label::new(None);
    action_status.set_wrap(true);
    action_status.set_halign(gtk::Align::Start);
    action_status.add_css_class("muted");

    let shortcut_card = card_box();
    let shortcut_title = localized_label("shortcut_title", language, bindings);
    shortcut_title.add_css_class("card-title");
    shortcut_title.set_halign(gtk::Align::Start);
    shortcut_card.append(&shortcut_title);
    let shortcut_help = localized_label("shortcut_help", language, bindings);
    shortcut_help.set_wrap(true);
    shortcut_help.add_css_class("muted");
    shortcut_card.append(&shortcut_help);
    let shortcut_status = gtk::Label::new(None);
    shortcut_status.set_halign(gtk::Align::Start);
    shortcut_status.add_css_class("muted");
    bind_language_shortcut_status(&shortcut_status, language, shortcut_mode, bindings);
    shortcut_card.append(&shortcut_status);
    let grave_button = localized_button("shortcut_grave", language, bindings, None);
    grave_button.add_css_class("secondary");
    let custom_button = localized_button("shortcut_custom", language, bindings, None);
    custom_button.add_css_class("secondary");
    let reset_button = localized_button("shortcut_reset", language, bindings, None);
    reset_button.add_css_class("secondary");
    shortcut_card.append(&grave_button);
    shortcut_card.append(&custom_button);
    shortcut_card.append(&reset_button);
    grave_button.connect_clicked({
        let busy = busy.clone();
        let status = action_status.clone();
        let language = language.clone();
        let mode = shortcut_mode.clone();
        let shortcut_status = shortcut_status.clone();
        move |_| {
            apply_keyboard_shortcut(
                &busy,
                &status,
                &shortcut_status,
                &language,
                &mode,
                Some("grave".to_owned()),
                LanguageShortcut::Grave,
            );
        }
    });
    custom_button.connect_clicked({
        let window = window.clone();
        let busy = busy.clone();
        let language = language.clone();
        let mode = shortcut_mode.clone();
        let status = shortcut_status.clone();
        let action_status = action_status.clone();
        move |_| {
            capture_language_shortcut(&window, &language, &mode, &status, &busy, &action_status)
        }
    });
    reset_button.connect_clicked({
        let busy = busy.clone();
        let action_status = action_status.clone();
        let language = language.clone();
        let mode = shortcut_mode.clone();
        let shortcut_status = shortcut_status.clone();
        move |_| {
            apply_keyboard_shortcut(
                &busy,
                &action_status,
                &shortcut_status,
                &language,
                &mode,
                None,
                LanguageShortcut::Manual,
            );
        }
    });
    body.append(&shortcut_card);

    let power_card = card_box();
    let power_title = localized_label("power_title", language, bindings);
    power_title.add_css_class("card-title");
    power_title.set_halign(gtk::Align::Start);
    power_card.append(&power_title);
    let shutdown_button = localized_button("shutdown_now", language, bindings, None);
    shutdown_button.add_css_class("action");
    power_card.append(&shutdown_button);

    let at_time_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let at_time_label = localized_label("shutdown_time_label", language, bindings);
    at_time_label.add_css_class("muted");
    let at_time = gtk::Entry::new();
    at_time.set_placeholder_text(Some("HH:MM"));
    at_time.set_width_chars(8);
    let schedule_at = localized_button("schedule_at_time", language, bindings, None);
    schedule_at.add_css_class("secondary");
    at_time_row.append(&at_time_label);
    at_time_row.append(&at_time);
    at_time_row.append(&schedule_at);
    power_card.append(&at_time_row);

    let delay_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let delay_label = localized_label("shutdown_delay_label", language, bindings);
    delay_label.add_css_class("muted");
    let delay_amount = gtk::SpinButton::with_range(1.0, 10080.0, 1.0);
    delay_amount.set_value(10.0);
    delay_amount.set_numeric(true);
    delay_amount.set_width_chars(6);
    let delay_unit = gtk::ComboBoxText::new();
    delay_unit.append(
        Some("minutes"),
        &i18n::translate(&language.borrow(), "minutes"),
    );
    delay_unit.append(Some("hours"), &i18n::translate(&language.borrow(), "hours"));
    delay_unit.set_active_id(Some("minutes"));
    delay_unit.set_size_request(120, -1);
    bind_delay_units(&delay_unit, language, bindings);
    let schedule_delay = localized_button("schedule_after", language, bindings, None);
    schedule_delay.add_css_class("secondary");
    delay_row.append(&delay_label);
    delay_row.append(&delay_amount);
    delay_row.append(&delay_unit);
    delay_row.append(&schedule_delay);
    power_card.append(&delay_row);

    let cancel_shutdown = localized_button("cancel_shutdown", language, bindings, None);
    cancel_shutdown.add_css_class("secondary");
    power_card.append(&cancel_shutdown);
    body.append(&power_card);

    let tools_card = card_box();
    let tools_title = localized_label("system_tools_title", language, bindings);
    tools_title.add_css_class("card-title");
    tools_title.set_halign(gtk::Align::Start);
    tools_card.append(&tools_title);
    let tool_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let monitor_button = localized_button("open_system_monitor", language, bindings, None);
    monitor_button.add_css_class("secondary");
    let clear_button = localized_button("clean_junk_ram", language, bindings, None);
    clear_button.add_css_class("secondary");
    tool_row.append(&monitor_button);
    tool_row.append(&clear_button);
    tools_card.append(&tool_row);
    let wine_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let wine_button = localized_button("install_wine", language, bindings, None);
    wine_button.add_css_class("secondary");
    wine_button.set_sensitive(false);
    let exe_button = localized_button("open_windows_program", language, bindings, None);
    exe_button.add_css_class("secondary");
    wine_row.append(&wine_button);
    wine_row.append(&exe_button);
    tools_card.append(&wine_row);
    tools_card.append(&action_status);
    body.append(&tools_card);

    connect_distro_detection(
        distro,
        &distro_label,
        &manager_label,
        &wine_button,
        language,
    );

    shutdown_button.connect_clicked({
        let window = window.clone();
        let busy = busy.clone();
        let status = action_status.clone();
        let language = language.clone();
        move |_| {
            confirm_operation(
                &window,
                &busy,
                &status,
                &language,
                i18n::translate(&language.borrow(), "action_confirm"),
                i18n::translate(&language.borrow(), "shutdown_now_confirm"),
                i18n::translate(&language.borrow(), "shutdown_now"),
                || linux::run_shutdown(&["-P", "now"]),
            );
        }
    });
    schedule_at.connect_clicked({
        let window = window.clone();
        let busy = busy.clone();
        let status = action_status.clone();
        let language = language.clone();
        let at_time = at_time.clone();
        move |_| {
            let Some(clock_time) = parse_clock_time(at_time.text().as_str()) else {
                status.set_text(&i18n::translate(
                    &language.borrow(),
                    "invalid_shutdown_time",
                ));
                return;
            };
            let detail = format!(
                "{} {clock_time}",
                i18n::translate(&language.borrow(), "shutdown_schedule_confirm")
            );
            let argument = clock_time.clone();
            confirm_operation(
                &window,
                &busy,
                &status,
                &language,
                i18n::translate(&language.borrow(), "action_confirm"),
                detail,
                i18n::translate(&language.borrow(), "schedule_at_time"),
                move || linux::run_shutdown(&["-P", &argument]),
            );
        }
    });
    schedule_delay.connect_clicked({
        let window = window.clone();
        let busy = busy.clone();
        let status = action_status.clone();
        let language = language.clone();
        let amount = delay_amount.clone();
        let unit = delay_unit.clone();
        move |_| {
            let value = amount.value_as_int();
            let minutes = if unit.active_id().as_deref() == Some("hours") {
                value.saturating_mul(60)
            } else {
                value
            };
            let delay = format!("+{minutes}");
            let detail = format!(
                "{} {value} {}",
                i18n::translate(&language.borrow(), "shutdown_schedule_confirm"),
                i18n::translate(
                    &language.borrow(),
                    if unit.active_id().as_deref() == Some("hours") {
                        "hours"
                    } else {
                        "minutes"
                    }
                )
            );
            confirm_operation(
                &window,
                &busy,
                &status,
                &language,
                i18n::translate(&language.borrow(), "action_confirm"),
                detail,
                i18n::translate(&language.borrow(), "schedule_after"),
                move || linux::run_shutdown(&["-P", &delay]),
            );
        }
    });
    cancel_shutdown.connect_clicked({
        let busy = busy.clone();
        let status = action_status.clone();
        let language = language.clone();
        move |_| run_action(&busy, &status, &language, || linux::run_shutdown(&["-c"]))
    });
    monitor_button.connect_clicked({
        let busy = busy.clone();
        let status = action_status.clone();
        let language = language.clone();
        move |_| run_action(&busy, &status, &language, linux::launch_system_monitor)
    });
    clear_button.connect_clicked({
        let window = window.clone();
        let busy = busy.clone();
        let status = action_status.clone();
        let language = language.clone();
        move |_| {
            confirm_operation(
                &window,
                &busy,
                &status,
                &language,
                i18n::translate(&language.borrow(), "action_confirm"),
                i18n::translate(&language.borrow(), "clean_junk_ram_confirm"),
                i18n::translate(&language.borrow(), "clean_junk_ram"),
                linux::clear_junk_and_ram,
            );
        }
    });
    wine_button.connect_clicked({
        let window = window.clone();
        let distro = distro.clone();
        let busy = busy.clone();
        let status = action_status.clone();
        let language = language.clone();
        move |_| {
            let manager = distro.borrow().as_ref().and_then(|info| info.manager);
            if let Some(manager) = manager {
                confirm_operation(
                    &window,
                    &busy,
                    &status,
                    &language,
                    i18n::translate(&language.borrow(), "action_confirm"),
                    i18n::translate(&language.borrow(), "wine_install_confirm"),
                    i18n::translate(&language.borrow(), "install_wine"),
                    move || linux::run_steps(manager.install_wine_steps()),
                );
            }
        }
    });
    exe_button.connect_clicked({
        let window = window.clone();
        let busy = busy.clone();
        let status = action_status.clone();
        let language = language.clone();
        move |_| {
            let busy = busy.clone();
            let status = status.clone();
            let language = language.clone();
            let action_language = language.clone();
            choose_executable(&window, &language, move |path| {
                run_action(&busy, &status, &action_language, move || {
                    linux::launch_windows_program(&path)
                });
            });
        }
    });

    scroll
}

fn build_disk_health_page(
    window: &gtk::ApplicationWindow,
    language: &Rc<RefCell<String>>,
    bindings: &TextBindings,
    activity: &Rc<Activity>,
    system_busy: &Rc<Cell<bool>>,
) -> (
    gtk::ScrolledWindow,
    gtk::Button,
    gtk::Button,
    gtk::Label,
    gtk::ProgressBar,
) {
    let (scroll, body) = make_page(
        "nav_disk_health",
        "disk_health_subtitle",
        language,
        bindings,
    );
    let devices = Rc::new(RefCell::new(Vec::<storage::BlockDevice>::new()));
    let selected_device = gtk::ComboBoxText::new();
    selected_device.set_hexpand(true);
    let refresh_devices = localized_button("disk_refresh_devices", language, bindings, None);
    refresh_devices.add_css_class("secondary");
    let device_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let device_label = localized_label("disk_select_device", language, bindings);
    device_label.add_css_class("muted");
    device_row.append(&device_label);
    device_row.append(&selected_device);
    device_row.append(&refresh_devices);
    body.append(&device_row);

    let info_card = card_box();
    let info_title = localized_label("disk_info_title", language, bindings);
    info_title.add_css_class("card-title");
    info_title.set_halign(gtk::Align::Start);
    info_card.append(&info_title);
    let info_grid = gtk::Grid::new();
    info_grid.set_column_spacing(24);
    info_grid.set_row_spacing(7);
    info_grid.set_column_homogeneous(false);
    let fields = Rc::new(RefCell::new(HashMap::<String, gtk::Label>::new()));
    for (row, key) in [
        (0, "disk_model"),
        (1, "disk_type"),
        (2, "disk_capacity"),
        (3, "disk_serial"),
        (4, "disk_firmware"),
        (5, "disk_transport"),
        (6, "disk_filesystem"),
        (7, "disk_mountpoint"),
        (8, "disk_smart_health"),
        (9, "disk_temperature"),
        (10, "disk_power_on_hours"),
        (11, "disk_power_cycles"),
        (12, "disk_reallocated_sectors"),
        (13, "disk_pending_sectors"),
        (14, "disk_uncorrectable_sectors"),
        (15, "disk_partition_table"),
    ] {
        add_storage_field(&info_grid, row, key, language, bindings, &fields);
    }
    info_card.append(&info_grid);
    let smart_actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let smart_refresh = localized_button("disk_read_smart", language, bindings, None);
    smart_refresh.add_css_class("secondary");
    let smart_short_test = localized_button("disk_smart_short_test", language, bindings, None);
    smart_short_test.add_css_class("secondary");
    let install_tools = localized_button("disk_install_tools", language, bindings, None);
    install_tools.add_css_class("secondary");
    smart_actions.append(&smart_refresh);
    smart_actions.append(&smart_short_test);
    smart_actions.append(&install_tools);
    info_card.append(&smart_actions);
    let info_status = localized_label("disk_idle", language, bindings);
    info_status.set_halign(gtk::Align::Start);
    info_status.set_wrap(true);
    info_status.add_css_class("muted");
    info_card.append(&info_status);
    body.append(&info_card);

    let scan_card = card_box();
    let scan_title = localized_label("disk_surface_title", language, bindings);
    scan_title.add_css_class("card-title");
    scan_title.set_halign(gtk::Align::Start);
    scan_card.append(&scan_title);
    let scan_help = localized_label("disk_surface_warning", language, bindings);
    scan_help.set_halign(gtk::Align::Start);
    scan_help.set_wrap(true);
    scan_help.add_css_class("muted");
    scan_card.append(&scan_help);
    let scan_controls = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let scan_start = localized_button("disk_start_scan", language, bindings, None);
    scan_start.add_css_class("action");
    let scan_cancel = localized_button("cancel_job", language, bindings, None);
    scan_cancel.add_css_class("secondary");
    scan_cancel.set_sensitive(false);
    scan_controls.append(&scan_start);
    scan_controls.append(&scan_cancel);
    scan_card.append(&scan_controls);
    let scan_progress = gtk::ProgressBar::new();
    scan_progress.set_show_text(true);
    scan_card.append(&scan_progress);
    let scan_status = localized_label("disk_idle", language, bindings);
    scan_status.set_halign(gtk::Align::Start);
    scan_status.set_wrap(true);
    scan_status.add_css_class("muted");
    scan_card.append(&scan_status);
    let map = Rc::new(RefCell::new(SurfaceMap::new(0)));
    let drawing = gtk::DrawingArea::new();
    drawing.set_content_width(760);
    drawing.set_content_height(350);
    drawing.set_hexpand(true);
    drawing.set_vexpand(false);
    drawing.add_css_class("surface-map");
    bind_surface_map(&drawing, &map);
    scan_card.append(&drawing);
    let legend = gtk::Box::new(gtk::Orientation::Horizontal, 18);
    let good_legend = legend_item("disk_good_blocks", "#2ecc71", language, bindings);
    let bad_legend = legend_item("disk_bad_blocks", "#ef4444", language, bindings);
    legend.append(&good_legend);
    legend.append(&bad_legend);
    scan_card.append(&legend);
    body.append(&scan_card);

    bind_storage_device_selector(&selected_device, &devices, language, bindings, false);
    refresh_devices.connect_clicked({
        let devices = devices.clone();
        let selector = selected_device.clone();
        let status = info_status.clone();
        let language = language.clone();
        move |_| refresh_storage_devices(&selector, &devices, &status, &language, false)
    });
    selected_device.connect_changed({
        let selector = selected_device.clone();
        let devices = devices.clone();
        let fields = fields.clone();
        let status = info_status.clone();
        let language = language.clone();
        move |_| {
            if let Some(device) = selected_storage_device(&selector, &devices) {
                populate_disk_fields(&device, &fields, &language);
                status.set_text(&i18n::translate(&language.borrow(), "disk_idle"));
            }
        }
    });
    refresh_storage_devices(&selected_device, &devices, &info_status, language, false);

    smart_refresh.connect_clicked({
        let selector = selected_device.clone();
        let devices = devices.clone();
        let fields = fields.clone();
        let status = info_status.clone();
        let language = language.clone();
        let busy = system_busy.clone();
        let activity = activity.clone();
        move |_| {
            if activity.running.get() {
                return;
            }
            let Some(device) = selected_storage_device(&selector, &devices) else {
                status.set_text(&i18n::translate(&language.borrow(), "disk_no_device"));
                return;
            };
            let target = storage::physical_disk(&device, &devices.borrow());
            refresh_smart_report(
                &target.path,
                &target.transport,
                &selector,
                &devices,
                &fields,
                &status,
                &language,
                &busy,
            );
        }
    });
    smart_short_test.connect_clicked({
        let window = window.clone();
        let selector = selected_device.clone();
        let devices = devices.clone();
        let status = info_status.clone();
        let language = language.clone();
        let busy = system_busy.clone();
        let activity = activity.clone();
        move |_| {
            if activity.running.get() {
                return;
            }
            let Some(device) = selected_storage_device(&selector, &devices) else {
                status.set_text(&i18n::translate(&language.borrow(), "disk_no_device"));
                return;
            };
            let target = storage::physical_disk(&device, &devices.borrow());
            let path = target.path;
            let transport = target.transport;
            confirm_operation(
                &window,
                &busy,
                &status,
                &language,
                i18n::translate(&language.borrow(), "action_confirm"),
                i18n::translate(&language.borrow(), "disk_smart_test_confirm"),
                i18n::translate(&language.borrow(), "disk_smart_short_test"),
                move || storage::run_smart_short_test(&path, &transport),
            );
        }
    });
    install_tools.connect_clicked({
        let window = window.clone();
        let status = info_status.clone();
        let language = language.clone();
        let busy = system_busy.clone();
        let activity = activity.clone();
        move |_| {
            if activity.running.get() {
                return;
            }
            confirm_operation(
                &window,
                &busy,
                &status,
                &language,
                i18n::translate(&language.borrow(), "action_confirm"),
                i18n::translate(&language.borrow(), "disk_install_tools_confirm"),
                i18n::translate(&language.borrow(), "disk_install_tools"),
                || {
                    let distro = linux::read_host_os_release()?;
                    let manager = distro
                        .manager
                        .ok_or_else(|| i18n::translate("en-US", "action_unsupported"))?;
                    linux::run_steps(manager.install_storage_tools_steps())
                },
            );
        }
    });
    scan_start.connect_clicked({
        let window = window.clone();
        let selector = selected_device.clone();
        let devices = devices.clone();
        let status = scan_status.clone();
        let progress = scan_progress.clone();
        let cancel = scan_cancel.clone();
        let drawing = drawing.clone();
        let map = map.clone();
        let language = language.clone();
        let activity = activity.clone();
        let busy = system_busy.clone();
        move |_| {
            if activity.running.get() || busy.get() {
                status.set_text(&i18n::translate(&language.borrow(), "action_running"));
                return;
            }
            let Some(device) = selected_storage_device(&selector, &devices) else {
                status.set_text(&i18n::translate(&language.borrow(), "disk_no_device"));
                return;
            };
            let snapshot = devices.borrow().clone();
            if storage::has_mounted_volume(&device, &snapshot) {
                status.set_text(&i18n::translate(&language.borrow(), "disk_unmount_first"));
                return;
            }
            ask_confirmation(
                &window,
                &language,
                i18n::translate(&language.borrow(), "action_confirm"),
                i18n::translate(&language.borrow(), "disk_surface_confirm"),
                i18n::translate(&language.borrow(), "disk_start_scan"),
                {
                    let status = status.clone();
                    let progress = progress.clone();
                    let cancel = cancel.clone();
                    let drawing = drawing.clone();
                    let map = map.clone();
                    let language = language.clone();
                    let activity = activity.clone();
                    move || {
                        start_surface_scan(
                            device, snapshot, &activity, &cancel, &status, &progress, &drawing,
                            &map, &language,
                        );
                    }
                },
            );
        }
    });
    connect_job_buttons(
        activity,
        &scan_start,
        &scan_cancel,
        &scan_status,
        &scan_progress,
        language,
    );

    (scroll, scan_start, scan_cancel, scan_status, scan_progress)
}

fn build_recovery_page(
    window: &gtk::ApplicationWindow,
    language: &Rc<RefCell<String>>,
    bindings: &TextBindings,
    activity: &Rc<Activity>,
) -> (
    gtk::ScrolledWindow,
    gtk::Button,
    gtk::Button,
    gtk::Label,
    gtk::ProgressBar,
) {
    let (scroll, body) = make_page("nav_recovery", "recovery_subtitle", language, bindings);
    let card = card_box();
    let devices = Rc::new(RefCell::new(Vec::<storage::BlockDevice>::new()));
    let source_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let source_label = localized_label("recovery_source", language, bindings);
    source_label.add_css_class("muted");
    let source = gtk::ComboBoxText::new();
    source.set_hexpand(true);
    let refresh = localized_button("disk_refresh_devices", language, bindings, None);
    refresh.add_css_class("secondary");
    source_row.append(&source_label);
    source_row.append(&source);
    source_row.append(&refresh);
    card.append(&source_row);

    let destination = Rc::new(RefCell::new(None::<PathBuf>));
    let destination_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let destination_label = gtk::Label::new(None);
    destination_label.add_css_class("muted");
    destination_label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    destination_label.set_hexpand(true);
    destination_label.set_halign(gtk::Align::Start);
    bind_path_label(
        &destination_label,
        "folder_none",
        &destination,
        language,
        bindings,
    );
    let choose_destination = localized_button("recovery_choose_folder", language, bindings, None);
    choose_destination.add_css_class("secondary");
    destination_row.append(&destination_label);
    destination_row.append(&choose_destination);
    card.append(&destination_row);

    let extension_filter_row = labeled_row("recovery_extensions", language, bindings);
    let extension_filter = gtk::Entry::new();
    extension_filter.set_hexpand(true);
    bind_entry_placeholder(
        &extension_filter,
        "recovery_extensions_hint",
        language,
        bindings,
    );
    extension_filter_row.append(&extension_filter);
    card.append(&extension_filter_row);

    let warning = localized_label("recovery_warning", language, bindings);
    warning.set_wrap(true);
    warning.set_halign(gtk::Align::Start);
    warning.add_css_class("muted");
    card.append(&warning);

    let action_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let start = localized_button("recovery_start", language, bindings, None);
    start.add_css_class("action");
    let cancel = localized_button("cancel_job", language, bindings, None);
    cancel.add_css_class("secondary");
    cancel.set_sensitive(false);
    action_row.append(&start);
    action_row.append(&cancel);
    card.append(&action_row);
    let progress = gtk::ProgressBar::new();
    progress.set_show_text(true);
    card.append(&progress);
    let status = localized_label("recovery_idle", language, bindings);
    status.set_wrap(true);
    status.set_halign(gtk::Align::Start);
    status.add_css_class("muted");
    card.append(&status);
    body.append(&card);

    let search_root = Rc::new(RefCell::new(None::<PathBuf>));
    let search_card = card_box();
    let search_title = localized_label("recovery_search_title", language, bindings);
    search_title.add_css_class("card-title");
    search_title.set_halign(gtk::Align::Start);
    search_card.append(&search_title);
    let name_filter_row = labeled_row("recovery_name_prefix", language, bindings);
    let name_filter = gtk::Entry::new();
    name_filter.set_hexpand(true);
    bind_entry_placeholder(
        &name_filter,
        "recovery_name_prefix_hint",
        language,
        bindings,
    );
    name_filter_row.append(&name_filter);
    search_card.append(&name_filter_row);
    let search_help = localized_label("recovery_search_help", language, bindings);
    search_help.set_wrap(true);
    search_help.set_halign(gtk::Align::Start);
    search_help.add_css_class("muted");
    search_card.append(&search_help);
    let search_button = localized_button("recovery_search_button", language, bindings, None);
    search_button.add_css_class("secondary");
    search_button.set_sensitive(false);
    search_card.append(&search_button);
    let search_status = localized_label("recovery_search_pick_destination", language, bindings);
    search_status.set_wrap(true);
    search_status.set_halign(gtk::Align::Start);
    search_status.add_css_class("muted");
    search_card.append(&search_status);
    let search_results = gtk::ListBox::new();
    search_results.set_selection_mode(gtk::SelectionMode::None);
    let search_results_scroll = gtk::ScrolledWindow::new();
    search_results_scroll.set_min_content_height(150);
    search_results_scroll.set_child(Some(&search_results));
    search_card.append(&search_results_scroll);
    body.append(&search_card);

    bind_storage_device_selector(&source, &devices, language, bindings, true);
    refresh.connect_clicked({
        let selector = source.clone();
        let devices = devices.clone();
        let status = status.clone();
        let language = language.clone();
        move |_| refresh_storage_devices(&selector, &devices, &status, &language, true)
    });
    refresh_storage_devices(&source, &devices, &status, language, true);

    choose_destination.connect_clicked({
        let parent = window.clone().upcast::<gtk::Window>();
        let destination = destination.clone();
        let destination_label = destination_label.clone();
        let search_root = search_root.clone();
        let search_button = search_button.clone();
        let search_status = search_status.clone();
        let search_results = search_results.clone();
        let language = language.clone();
        move |_| {
            choose_path(
                &parent,
                gtk::FileChooserAction::SelectFolder,
                &i18n::translate(&language.borrow(), "recovery_choose_folder"),
                &language,
                {
                    let destination = destination.clone();
                    let destination_label = destination_label.clone();
                    let search_root = search_root.clone();
                    let search_button = search_button.clone();
                    let search_status = search_status.clone();
                    let search_results = search_results.clone();
                    let language = language.clone();
                    move |path| {
                        destination_label.set_text(&path.display().to_string());
                        *search_root.borrow_mut() = Some(path.clone());
                        *destination.borrow_mut() = Some(path);
                        search_button.set_sensitive(true);
                        clear_list_box(&search_results);
                        search_status.set_text(&i18n::translate(
                            &language.borrow(),
                            "recovery_search_ready",
                        ));
                    }
                },
            );
        }
    });
    start.connect_clicked({
        let window = window.clone();
        let selector = source.clone();
        let devices = devices.clone();
        let destination = destination.clone();
        let status = status.clone();
        let progress = progress.clone();
        let cancel = cancel.clone();
        let language = language.clone();
        let activity = activity.clone();
        let extension_filter = extension_filter.clone();
        move |_| {
            if activity.running.get() {
                return;
            }
            let Some(device) = selected_storage_device(&selector, &devices) else {
                status.set_text(&i18n::translate(&language.borrow(), "disk_no_device"));
                return;
            };
            let Some(destination) = destination.borrow().clone() else {
                status.set_text(&i18n::translate(
                    &language.borrow(),
                    "recovery_choose_folder",
                ));
                return;
            };
            match storage::destination_is_source_disk(&device, &destination, &devices.borrow()) {
                Ok(true) => {
                    status.set_text(&i18n::translate(&language.borrow(), "recovery_same_disk"));
                    return;
                }
                Err(error) => {
                    status.set_text(&format!(
                        "{}: {error}",
                        i18n::translate(&language.borrow(), "recovery_destination_check_failed")
                    ));
                    return;
                }
                Ok(false) => {}
            }
            let file_extensions = match storage::parse_file_extensions(&extension_filter.text()) {
                Ok(file_extensions) => file_extensions,
                Err(error) => {
                    status.set_text(&format!(
                        "{}: {error}",
                        i18n::translate(&language.borrow(), "recovery_extension_invalid")
                    ));
                    return;
                }
            };
            ask_confirmation(
                &window,
                &language,
                i18n::translate(&language.borrow(), "action_confirm"),
                i18n::translate(&language.borrow(), "recovery_start_confirm"),
                i18n::translate(&language.borrow(), "recovery_start"),
                {
                    let status = status.clone();
                    let progress = progress.clone();
                    let cancel = cancel.clone();
                    let language = language.clone();
                    let activity = activity.clone();
                    move || {
                        start_recovery_job(
                            device,
                            destination,
                            file_extensions,
                            &activity,
                            &cancel,
                            &status,
                            &progress,
                            &language,
                        );
                    }
                },
            );
        }
    });

    search_button.connect_clicked({
        let search_root = search_root.clone();
        let name_filter = name_filter.clone();
        let extension_filter = extension_filter.clone();
        let search_status = search_status.clone();
        let search_results = search_results.clone();
        let activity = activity.clone();
        let language = language.clone();
        move |button| {
            if activity.running.get() {
                search_status.set_text(&i18n::translate(&language.borrow(), "action_running"));
                return;
            }
            let Some(root) = search_root.borrow().clone() else {
                search_status.set_text(&i18n::translate(
                    &language.borrow(),
                    "recovery_search_pick_destination",
                ));
                return;
            };
            let file_extensions = match storage::parse_file_extensions(&extension_filter.text()) {
                Ok(file_extensions) => file_extensions,
                Err(error) => {
                    search_status.set_text(&format!(
                        "{}: {error}",
                        i18n::translate(&language.borrow(), "recovery_extension_invalid")
                    ));
                    return;
                }
            };

            clear_list_box(&search_results);
            search_status.set_text(&i18n::translate(
                &language.borrow(),
                "recovery_search_running",
            ));
            button.set_sensitive(false);
            let name_prefix = name_filter.text().to_string();
            let (sender, receiver) = mpsc::channel();
            thread::spawn(move || {
                let results = storage::search_recovered_files(
                    &root,
                    &name_prefix,
                    &file_extensions,
                    storage::MAX_RECOVERY_SEARCH_RESULTS,
                );
                let _ = sender.send(results);
            });

            let button = button.clone();
            let search_status = search_status.clone();
            let search_results = search_results.clone();
            let language = language.clone();
            glib::timeout_add_local(Duration::from_millis(100), move || {
                match receiver.try_recv() {
                    Ok(Ok(results)) => {
                        for path in &results.files {
                            let label = gtk::Label::new(Some(&path.display().to_string()));
                            label.set_halign(gtk::Align::Start);
                            label.set_wrap(true);
                            label.set_selectable(true);
                            label.set_margin_top(4);
                            label.set_margin_bottom(4);
                            label.set_margin_start(6);
                            label.set_margin_end(6);
                            search_results.append(&label);
                        }
                        let message_key = if results.files.is_empty() {
                            "recovery_search_no_matches"
                        } else {
                            "recovery_search_found"
                        };
                        let mut message = format!(
                            "{}: {}",
                            i18n::translate(&language.borrow(), message_key),
                            results.files.len()
                        );
                        if results.truncated {
                            message.push_str(" · ");
                            message.push_str(&i18n::translate(
                                &language.borrow(),
                                "recovery_search_limit",
                            ));
                        }
                        search_status.set_text(&message);
                        button.set_sensitive(true);
                        glib::ControlFlow::Break
                    }
                    Ok(Err(error)) => {
                        search_status.set_text(&format!(
                            "{}: {error}",
                            i18n::translate(&language.borrow(), "recovery_search_failed")
                        ));
                        button.set_sensitive(true);
                        glib::ControlFlow::Break
                    }
                    Err(TryRecvError::Disconnected) => {
                        search_status.set_text(&i18n::translate(
                            &language.borrow(),
                            "recovery_search_failed",
                        ));
                        button.set_sensitive(true);
                        glib::ControlFlow::Break
                    }
                    Err(TryRecvError::Empty) => glib::ControlFlow::Continue,
                }
            });
        }
    });
    connect_job_buttons(activity, &start, &cancel, &status, &progress, language);

    (scroll, start, cancel, status, progress)
}

const SURFACE_MAP_COLUMNS: usize = 128;
const SURFACE_MAP_ROWS: usize = 58;

struct SurfaceMap {
    cells: Vec<u8>,
    total_blocks: u64,
}

impl SurfaceMap {
    fn new(size_bytes: u64) -> Self {
        Self {
            cells: vec![0; SURFACE_MAP_COLUMNS * SURFACE_MAP_ROWS],
            total_blocks: (size_bytes / storage::SURFACE_BLOCK_BYTES).max(1),
        }
    }

    fn mark_progress(&mut self, percent: f64) {
        let fraction = percent.clamp(0.0, 100.0) / 100.0;
        let completed = if fraction > 0.0 {
            (fraction * self.cells.len() as f64).ceil() as usize
        } else {
            0
        };
        for cell in self.cells.iter_mut().take(completed) {
            if *cell == 0 {
                *cell = 1;
            }
        }
    }

    fn mark_bad_block(&mut self, block: u64) {
        let cell = ((block as u128 * self.cells.len() as u128) / self.total_blocks as u128)
            .min(self.cells.len().saturating_sub(1) as u128) as usize;
        if let Some(state) = self.cells.get_mut(cell) {
            *state = 2;
        }
    }
}

fn add_storage_field(
    grid: &gtk::Grid,
    row: i32,
    key: &str,
    language: &Rc<RefCell<String>>,
    bindings: &TextBindings,
    values: &Rc<RefCell<HashMap<String, gtk::Label>>>,
) {
    let title = localized_label(key, language, bindings);
    title.add_css_class("muted");
    title.set_halign(gtk::Align::Start);
    let value = gtk::Label::new(Some("—"));
    value.set_halign(gtk::Align::Start);
    value.set_selectable(true);
    value.set_hexpand(true);
    grid.attach(&title, 0, row, 1, 1);
    grid.attach(&value, 1, row, 1, 1);
    values.borrow_mut().insert(key.to_owned(), value);
}

fn legend_item(
    key: &str,
    color: &str,
    language: &Rc<RefCell<String>>,
    bindings: &TextBindings,
) -> gtk::Box {
    let item = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    let dot = gtk::Label::new(None);
    dot.set_markup(&format!("<span foreground=\"{color}\">●</span>"));
    item.append(&dot);
    let text = localized_label(key, language, bindings);
    text.add_css_class("muted");
    item.append(&text);
    item
}

fn bind_surface_map(drawing: &gtk::DrawingArea, map: &Rc<RefCell<SurfaceMap>>) {
    let map = map.clone();
    drawing.set_draw_func(move |_, context, width, height| {
        let width = width as f64;
        let height = height as f64;
        context.set_source_rgb(0.075, 0.09, 0.11);
        let _ = context.paint();
        let map = map.borrow();
        let cell_width = width / SURFACE_MAP_COLUMNS as f64;
        let cell_height = height / SURFACE_MAP_ROWS as f64;
        let radius = (cell_width.min(cell_height) * 0.35).max(1.0);
        for (index, state) in map.cells.iter().enumerate() {
            let column = index % SURFACE_MAP_COLUMNS;
            let row = index / SURFACE_MAP_COLUMNS;
            match state {
                1 => context.set_source_rgb(0.15, 0.78, 0.38),
                2 => context.set_source_rgb(0.94, 0.23, 0.26),
                _ => context.set_source_rgb(0.24, 0.29, 0.34),
            }
            context.arc(
                column as f64 * cell_width + cell_width / 2.0,
                row as f64 * cell_height + cell_height / 2.0,
                radius,
                0.0,
                std::f64::consts::TAU,
            );
            let _ = context.fill();
        }
    });
}

fn bind_storage_device_selector(
    selector: &gtk::ComboBoxText,
    devices: &Rc<RefCell<Vec<storage::BlockDevice>>>,
    language: &Rc<RefCell<String>>,
    bindings: &TextBindings,
    prefer_partition: bool,
) {
    let selector = selector.clone();
    let devices = devices.clone();
    let language = language.clone();
    bindings.borrow_mut().push((
        if prefer_partition {
            "__recovery_device_options".to_owned()
        } else {
            "__disk_device_options".to_owned()
        },
        Rc::new(move |_| {
            populate_storage_selector(&selector, &devices.borrow(), prefer_partition, &language);
        }),
    ));
}

fn populate_storage_selector(
    selector: &gtk::ComboBoxText,
    devices: &[storage::BlockDevice],
    prefer_partition: bool,
    _language: &Rc<RefCell<String>>,
) {
    let previous = selector.active_id().map(|id| id.to_string());
    let selectable = devices
        .iter()
        .filter(|device| device.is_selectable())
        .collect::<Vec<_>>();
    selector.remove_all();
    for device in &selectable {
        selector.append(Some(&device.path), &storage_device_label(device));
    }
    let selected = previous
        .filter(|path| selectable.iter().any(|device| device.path == *path))
        .or_else(|| {
            let preferred_kind = if prefer_partition { "part" } else { "disk" };
            selectable
                .iter()
                .find(|device| {
                    device.kind == preferred_kind && !storage::has_mounted_volume(device, devices)
                })
                .or_else(|| {
                    selectable.iter().find(|device| {
                        device.kind == "part" && !storage::has_mounted_volume(device, devices)
                    })
                })
                .or_else(|| {
                    selectable
                        .iter()
                        .find(|device| device.kind == preferred_kind)
                })
                .or_else(|| selectable.first())
                .map(|device| device.path.clone())
        });
    selector.set_active_id(selected.as_deref());
    selector.set_sensitive(!selectable.is_empty());
}

fn storage_device_label(device: &storage::BlockDevice) -> String {
    let model = if device.model.is_empty() {
        device.media_kind().to_owned()
    } else {
        format!("{} · {}", device.media_kind(), device.model)
    };
    format!(
        "{}  ·  {}  ·  {}",
        device.path,
        storage::format_capacity(device.size_bytes),
        model
    )
}

fn selected_storage_device(
    selector: &gtk::ComboBoxText,
    devices: &Rc<RefCell<Vec<storage::BlockDevice>>>,
) -> Option<storage::BlockDevice> {
    let path = selector.active_id()?.to_string();
    devices
        .borrow()
        .iter()
        .find(|device| device.path == path && device.is_selectable())
        .cloned()
}

fn refresh_storage_devices(
    selector: &gtk::ComboBoxText,
    devices: &Rc<RefCell<Vec<storage::BlockDevice>>>,
    status: &gtk::Label,
    language: &Rc<RefCell<String>>,
    prefer_partition: bool,
) {
    status.set_text(&i18n::translate(&language.borrow(), "disk_loading_devices"));
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let _ = sender.send(storage::list_block_devices());
    });
    let selector = selector.clone();
    let devices = devices.clone();
    let status = status.clone();
    let language = language.clone();
    glib::timeout_add_local(Duration::from_millis(80), move || {
        match receiver.try_recv() {
            Ok(Ok(found)) => {
                let count = found.iter().filter(|device| device.is_selectable()).count();
                *devices.borrow_mut() = found;
                populate_storage_selector(
                    &selector,
                    &devices.borrow(),
                    prefer_partition,
                    &language,
                );
                status.set_text(&format!(
                    "{}: {count}",
                    i18n::translate(&language.borrow(), "disk_devices_found")
                ));
                glib::ControlFlow::Break
            }
            Ok(Err(error)) => {
                status.set_text(&format!(
                    "{}: {error}",
                    i18n::translate(&language.borrow(), "disk_device_list_failed")
                ));
                glib::ControlFlow::Break
            }
            Err(TryRecvError::Disconnected) => glib::ControlFlow::Break,
            Err(TryRecvError::Empty) => glib::ControlFlow::Continue,
        }
    });
}

fn populate_disk_fields(
    device: &storage::BlockDevice,
    fields: &Rc<RefCell<HashMap<String, gtk::Label>>>,
    language: &Rc<RefCell<String>>,
) {
    let mut values = HashMap::<&str, String>::new();
    values.insert(
        "disk_model",
        if device.model.is_empty() {
            "—".to_owned()
        } else {
            device.model.clone()
        },
    );
    values.insert("disk_type", device.media_kind().to_owned());
    values.insert("disk_capacity", storage::format_capacity(device.size_bytes));
    values.insert(
        "disk_serial",
        if device.serial.is_empty() {
            "—".to_owned()
        } else {
            device.serial.clone()
        },
    );
    values.insert("disk_firmware", "—".to_owned());
    values.insert(
        "disk_transport",
        if device.transport.is_empty() {
            "—".to_owned()
        } else {
            device.transport.to_uppercase()
        },
    );
    values.insert(
        "disk_filesystem",
        if device.filesystem.is_empty() {
            "—".to_owned()
        } else {
            device.filesystem.clone()
        },
    );
    values.insert(
        "disk_partition_table",
        if device.partition_table.is_empty() {
            "—".to_owned()
        } else {
            device.partition_table.to_uppercase()
        },
    );
    values.insert(
        "disk_mountpoint",
        if device.mountpoints.is_empty() {
            i18n::translate(&language.borrow(), "disk_not_mounted")
        } else {
            device.mountpoints.join(", ")
        },
    );
    for key in [
        "disk_smart_health",
        "disk_temperature",
        "disk_power_on_hours",
        "disk_power_cycles",
        "disk_reallocated_sectors",
        "disk_pending_sectors",
        "disk_uncorrectable_sectors",
    ] {
        values.insert(key, "—".to_owned());
    }
    let fields = fields.borrow();
    for (key, value) in values {
        if let Some(label) = fields.get(key) {
            label.set_text(&value);
        }
    }
}

fn refresh_smart_report(
    path: &str,
    transport: &str,
    selector: &gtk::ComboBoxText,
    devices: &Rc<RefCell<Vec<storage::BlockDevice>>>,
    fields: &Rc<RefCell<HashMap<String, gtk::Label>>>,
    status: &gtk::Label,
    language: &Rc<RefCell<String>>,
    busy: &Rc<Cell<bool>>,
) {
    if busy.replace(true) {
        return;
    }
    status.set_text(&i18n::translate(&language.borrow(), "action_running"));
    let requested_path = path.to_owned();
    let path = requested_path.clone();
    let transport = transport.to_owned();
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let _ = sender.send(storage::read_smart_report(&path, &transport));
    });
    let selector = selector.clone();
    let devices = devices.clone();
    let fields = fields.clone();
    let status = status.clone();
    let language = language.clone();
    let busy = busy.clone();
    glib::timeout_add_local(Duration::from_millis(100), move || {
        match receiver.try_recv() {
            Ok(Ok(report)) => {
                let selected_path = selected_storage_device(&selector, &devices)
                    .map(|selected| storage::physical_disk(&selected, &devices.borrow()).path);
                if selected_path.as_deref() != Some(requested_path.as_str()) {
                    busy.set(false);
                    return glib::ControlFlow::Break;
                }
                let mut values = HashMap::<&str, String>::new();
                values.insert(
                    "disk_smart_health",
                    match report.health_passed {
                        Some(true) => i18n::translate(&language.borrow(), "disk_health_passed"),
                        Some(false) => i18n::translate(&language.borrow(), "disk_health_failed"),
                        None => i18n::translate(&language.borrow(), "disk_smart_unavailable"),
                    },
                );
                values.insert(
                    "disk_temperature",
                    report
                        .temperature_c
                        .map(|value| format!("{value} °C"))
                        .unwrap_or_else(|| "—".to_owned()),
                );
                values.insert(
                    "disk_power_on_hours",
                    report
                        .power_on_hours
                        .map(|value| value.to_string())
                        .unwrap_or_else(|| "—".to_owned()),
                );
                values.insert(
                    "disk_power_cycles",
                    report
                        .power_cycles
                        .map(|value| value.to_string())
                        .unwrap_or_else(|| "—".to_owned()),
                );
                values.insert(
                    "disk_reallocated_sectors",
                    report
                        .reallocated_sectors
                        .map(|value| value.to_string())
                        .unwrap_or_else(|| "—".to_owned()),
                );
                values.insert(
                    "disk_pending_sectors",
                    report
                        .pending_sectors
                        .map(|value| value.to_string())
                        .unwrap_or_else(|| "—".to_owned()),
                );
                values.insert(
                    "disk_uncorrectable_sectors",
                    report
                        .uncorrectable_sectors
                        .or(report.media_errors)
                        .map(|value| value.to_string())
                        .unwrap_or_else(|| "—".to_owned()),
                );
                let fields = fields.borrow();
                for (key, value) in values {
                    if let Some(label) = fields.get(key) {
                        label.set_text(&value);
                    }
                }
                if !report.model.is_empty() {
                    if let Some(label) = fields.get("disk_model") {
                        label.set_text(&report.model);
                    }
                }
                if !report.serial.is_empty() {
                    if let Some(label) = fields.get("disk_serial") {
                        label.set_text(&report.serial);
                    }
                }
                if !report.firmware.is_empty() {
                    if let Some(label) = fields.get("disk_firmware") {
                        label.set_text(&report.firmware);
                    }
                }
                status.set_text(&i18n::translate(
                    &language.borrow(),
                    "disk_smart_read_complete",
                ));
                busy.set(false);
                glib::ControlFlow::Break
            }
            Ok(Err(error)) => {
                let selected_path = selected_storage_device(&selector, &devices)
                    .map(|selected| storage::physical_disk(&selected, &devices.borrow()).path);
                if selected_path.as_deref() == Some(requested_path.as_str()) {
                    status.set_text(&format!(
                        "{}: {error}",
                        i18n::translate(&language.borrow(), "disk_smart_read_failed")
                    ));
                }
                busy.set(false);
                glib::ControlFlow::Break
            }
            Err(TryRecvError::Disconnected) => {
                status.set_text(&i18n::translate(&language.borrow(), "action_failed"));
                busy.set(false);
                glib::ControlFlow::Break
            }
            Err(TryRecvError::Empty) => glib::ControlFlow::Continue,
        }
    });
}

fn start_surface_scan(
    device: storage::BlockDevice,
    devices: Vec<storage::BlockDevice>,
    activity: &Rc<Activity>,
    cancel: &gtk::Button,
    status: &gtk::Label,
    progress: &gtk::ProgressBar,
    drawing: &gtk::DrawingArea,
    map: &Rc<RefCell<SurfaceMap>>,
    language: &Rc<RefCell<String>>,
) {
    if activity.running.replace(true) {
        return;
    }
    *map.borrow_mut() = SurfaceMap::new(device.size_bytes);
    drawing.queue_draw();
    progress.set_fraction(0.0);
    progress.set_text(Some("0%"));
    status.set_text(&i18n::translate(&language.borrow(), "disk_scan_running"));
    let control = JobControl::default();
    *activity.control.borrow_mut() = Some(control.clone());
    cancel.set_sensitive(true);
    for button in activity.start_buttons.borrow().iter() {
        button.set_sensitive(false);
    }
    let (sender, receiver) = mpsc::channel();
    storage::start_surface_scan(device, devices, control.clone(), sender);
    let activity = activity.clone();
    let cancel = cancel.clone();
    let status = status.clone();
    let progress = progress.clone();
    let drawing = drawing.clone();
    let map = map.clone();
    let language = language.clone();
    let mut latest_percent = 0.0;
    let mut bad_blocks_found = 0u64;
    let scan_started_at = Instant::now();
    let mut last_heartbeat_at = Instant::now();
    glib::timeout_add_local(Duration::from_millis(80), move || {
        match receiver.try_recv() {
            Ok(storage::SurfaceEvent::Progress(percent)) => {
                latest_percent = percent;
                if percent <= 0.0 {
                    progress.pulse();
                } else {
                    progress.set_fraction((percent / 100.0).clamp(0.0, 1.0));
                }
                progress.set_text(Some(&format!("{percent:.2}%")));
                map.borrow_mut().mark_progress(percent);
                drawing.queue_draw();
                status.set_text(&format!(
                    "{} · {percent:.2}% · {:02}:{:02}",
                    i18n::translate(&language.borrow(), "disk_scan_running"),
                    scan_started_at.elapsed().as_secs() / 60,
                    scan_started_at.elapsed().as_secs() % 60
                ));
                last_heartbeat_at = Instant::now();
                glib::ControlFlow::Continue
            }
            Ok(storage::SurfaceEvent::BadBlock(block)) => {
                bad_blocks_found = bad_blocks_found.saturating_add(1);
                map.borrow_mut().mark_bad_block(block);
                drawing.queue_draw();
                status.set_text(&format!(
                    "{} · {:.2}% · {}: {bad_blocks_found}",
                    i18n::translate(&language.borrow(), "disk_scan_running"),
                    latest_percent,
                    i18n::translate(&language.borrow(), "disk_scan_bad_found")
                ));
                glib::ControlFlow::Continue
            }
            Ok(storage::SurfaceEvent::Finished(bad_blocks)) => {
                progress.set_fraction(1.0);
                progress.set_text(Some("100%"));
                map.borrow_mut().mark_progress(100.0);
                drawing.queue_draw();
                status.set_text(&if bad_blocks == 0 {
                    i18n::translate(&language.borrow(), "disk_scan_clean")
                } else {
                    format!(
                        "{}: {bad_blocks}",
                        i18n::translate(&language.borrow(), "disk_scan_bad_found")
                    )
                });
                finish_activity(&activity, &control);
                cancel.set_sensitive(false);
                glib::ControlFlow::Break
            }
            Ok(storage::SurfaceEvent::Failed(error)) => {
                status.set_text(&format!(
                    "{}: {error}",
                    i18n::translate(&language.borrow(), "disk_scan_failed")
                ));
                finish_activity(&activity, &control);
                cancel.set_sensitive(false);
                glib::ControlFlow::Break
            }
            Ok(storage::SurfaceEvent::Cancelled) => {
                status.set_text(&i18n::translate(&language.borrow(), "status_cancelled"));
                finish_activity(&activity, &control);
                cancel.set_sensitive(false);
                glib::ControlFlow::Break
            }
            Err(TryRecvError::Disconnected) => {
                status.set_text(&i18n::translate(&language.borrow(), "job_unexpected_stop"));
                finish_activity(&activity, &control);
                cancel.set_sensitive(false);
                glib::ControlFlow::Break
            }
            Err(TryRecvError::Empty) => {
                if latest_percent <= 0.0 {
                    progress.pulse();
                }
                if last_heartbeat_at.elapsed() >= Duration::from_secs(1) {
                    status.set_text(&format!(
                        "{} · {:.2}% · {:02}:{:02}",
                        i18n::translate(&language.borrow(), "disk_scan_running"),
                        latest_percent,
                        scan_started_at.elapsed().as_secs() / 60,
                        scan_started_at.elapsed().as_secs() % 60
                    ));
                    last_heartbeat_at = Instant::now();
                }
                glib::ControlFlow::Continue
            }
        }
    });
}

fn start_recovery_job(
    device: storage::BlockDevice,
    destination: PathBuf,
    file_extensions: Vec<String>,
    activity: &Rc<Activity>,
    cancel: &gtk::Button,
    status: &gtk::Label,
    progress: &gtk::ProgressBar,
    language: &Rc<RefCell<String>>,
) {
    if activity.running.replace(true) {
        return;
    }
    progress.set_fraction(0.0);
    progress.set_text(Some(&i18n::translate(
        &language.borrow(),
        "recovery_running",
    )));
    status.set_text(&i18n::translate(&language.borrow(), "recovery_running"));
    let control = JobControl::default();
    *activity.control.borrow_mut() = Some(control.clone());
    cancel.set_sensitive(true);
    for button in activity.start_buttons.borrow().iter() {
        button.set_sensitive(false);
    }
    let (sender, receiver) = mpsc::channel();
    storage::start_file_recovery(
        device,
        destination,
        file_extensions,
        control.clone(),
        sender,
    );
    watch_job(
        receiver,
        control,
        activity,
        cancel,
        status,
        progress,
        "recovery_finished",
        language,
    );
}

fn ask_confirmation<F>(
    parent: &gtk::ApplicationWindow,
    language: &Rc<RefCell<String>>,
    title: String,
    detail: String,
    accept_label: String,
    operation: F,
) where
    F: FnOnce() + 'static,
{
    let dialog = gtk::MessageDialog::builder()
        .transient_for(parent)
        .modal(true)
        .message_type(gtk::MessageType::Warning)
        .buttons(gtk::ButtonsType::None)
        .text(title)
        .secondary_text(detail)
        .build();
    dialog.add_button(
        &i18n::translate(&language.borrow(), "cancel_job"),
        gtk::ResponseType::Cancel,
    );
    dialog.add_button(&accept_label, gtk::ResponseType::Accept);
    dialog.set_default_response(gtk::ResponseType::Cancel);
    let operation = Rc::new(RefCell::new(Some(operation)));
    dialog.connect_response({
        let operation = operation.clone();
        move |dialog, response| {
            if response == gtk::ResponseType::Accept {
                if let Some(operation) = operation.borrow_mut().take() {
                    operation();
                }
            }
            dialog.close();
        }
    });
    dialog.present();
}

fn bind_tooltip(
    widget: &gtk::Widget,
    key: &str,
    language: &Rc<RefCell<String>>,
    bindings: &TextBindings,
) {
    widget.set_tooltip_text(Some(&i18n::translate(&language.borrow(), key)));
    let widget = widget.clone();
    let key = key.to_owned();
    bindings.borrow_mut().push((
        key.clone(),
        Rc::new(move |text| widget.set_tooltip_text(Some(text))),
    ));
}

fn build_url_page(
    window: &gtk::ApplicationWindow,
    language: &Rc<RefCell<String>>,
    bindings: &TextBindings,
    activity: &Rc<Activity>,
) -> (
    gtk::ScrolledWindow,
    gtk::Button,
    gtk::Button,
    gtk::Label,
    gtk::ProgressBar,
) {
    let (scroll, body) = make_page("url_title", "url_subtitle", language, bindings);
    let card = card_box();
    let url = gtk::Entry::new();
    url.set_placeholder_text(Some(&i18n::translate(
        &language.borrow(),
        "url_placeholder",
    )));
    bind_entry_placeholder(&url, "url_placeholder", language, bindings);
    url.set_hexpand(true);
    url.add_css_class("url-entry");
    card.append(&url);

    let format_row = labeled_row("format_label", language, bindings);
    let format = gtk::ComboBoxText::new();
    format.append(
        Some("mp4"),
        &i18n::translate(&language.borrow(), "format_mp4"),
    );
    format.append(
        Some("m4a"),
        &i18n::translate(&language.borrow(), "format_m4a"),
    );
    format.append(
        Some("flac"),
        &i18n::translate(&language.borrow(), "format_flac"),
    );
    format.set_active_id(Some("mp4"));
    format.set_hexpand(true);
    bind_download_format_options(&format, language, bindings);
    format_row.append(&format);
    card.append(&format_row);

    let destination_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let folder = Rc::new(RefCell::new(None::<PathBuf>));
    let folder_label = gtk::Label::new(None);
    folder_label.add_css_class("muted");
    folder_label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    folder_label.set_hexpand(true);
    folder_label.set_halign(gtk::Align::Start);
    bind_path_label(&folder_label, "folder_none", &folder, language, bindings);
    let choose_folder = localized_button("choose_folder", language, bindings, None);
    choose_folder.add_css_class("secondary");
    destination_row.append(&folder_label);
    destination_row.append(&choose_folder);
    card.append(&destination_row);

    let action_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let start = localized_button("start_download", language, bindings, None);
    start.add_css_class("action");
    let cancel = localized_button("cancel_job", language, bindings, None);
    cancel.add_css_class("secondary");
    cancel.set_sensitive(false);
    action_row.append(&start);
    action_row.append(&cancel);
    card.append(&action_row);

    let progress = gtk::ProgressBar::new();
    progress.set_show_text(true);
    progress.set_fraction(0.0);
    card.append(&progress);
    let status = localized_label("status_ready_download", language, bindings);
    status.set_wrap(true);
    status.set_halign(gtk::Align::Start);
    status.add_css_class("muted");
    card.append(&status);
    let history = localized_label("history_path", language, bindings);
    history.add_css_class("muted");
    history.set_halign(gtk::Align::Start);
    history.set_wrap(true);
    card.append(&history);
    body.append(&card);

    choose_folder.connect_clicked({
        let window = window.clone().upcast::<gtk::Window>();
        let folder = folder.clone();
        let folder_label = folder_label.clone();
        let language = language.clone();
        move |_| {
            choose_path(
                &window,
                gtk::FileChooserAction::SelectFolder,
                &i18n::translate(&language.borrow(), "choose_folder"),
                &language,
                {
                    let folder = folder.clone();
                    let folder_label = folder_label.clone();
                    move |path| {
                        folder_label.set_text(&path.display().to_string());
                        *folder.borrow_mut() = Some(path);
                    }
                },
            );
        }
    });

    start.connect_clicked({
        let url = url.clone();
        let folder = folder.clone();
        let format = format.clone();
        let status = status.clone();
        let progress = progress.clone();
        let activity = activity.clone();
        let language = language.clone();
        let cancel = cancel.clone();
        move |_| {
            if activity.running.get() {
                return;
            }
            let url_value = match jobs::validate_http_url(&url.text()) {
                Ok(url) => url,
                Err(_) => {
                    status.set_text(&i18n::translate(&language.borrow(), "download_error_url"));
                    return;
                }
            };
            let Some(folder_path) = folder.borrow().clone() else {
                status.set_text(&i18n::translate(
                    &language.borrow(),
                    "download_error_folder",
                ));
                return;
            };
            if let Err(error) = jobs::append_url_history(&url_value) {
                status.set_text(&error);
                return;
            }
            let format = match format.active_id().as_deref() {
                Some("m4a") => DownloadFormat::M4a,
                Some("flac") => DownloadFormat::Flac,
                _ => DownloadFormat::Mp4,
            };
            let control = JobControl::default();
            let (sender, receiver) = mpsc::channel();
            activity.running.set(true);
            *activity.control.borrow_mut() = Some(control.clone());
            status.set_text(&i18n::translate(&language.borrow(), "action_running"));
            progress.set_fraction(0.0);
            progress.set_text(Some("0%"));
            jobs::run_download(url_value, folder_path, format, control.clone(), sender);
            watch_job(
                receiver,
                control,
                &activity,
                &cancel,
                &status,
                &progress,
                "download_complete",
                &language,
            );
        }
    });

    (scroll, start, cancel, status, progress)
}

fn build_convert_page(
    window: &gtk::ApplicationWindow,
    language: &Rc<RefCell<String>>,
    bindings: &TextBindings,
    activity: &Rc<Activity>,
    presets: &[ConversionPreset],
) -> (
    gtk::ScrolledWindow,
    gtk::Button,
    gtk::Button,
    gtk::Label,
    gtk::ProgressBar,
) {
    let (scroll, body) = make_page("nav_convert", "convert_subtitle", language, bindings);
    let card = card_box();
    let selected_source = Rc::new(RefCell::new(None::<PathBuf>));
    let source_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let source_label = gtk::Label::new(None);
    source_label.add_css_class("muted");
    source_label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    source_label.set_hexpand(true);
    source_label.set_halign(gtk::Align::Start);
    bind_path_label(
        &source_label,
        "source_none",
        &selected_source,
        language,
        bindings,
    );
    let choose_source = localized_button("choose_source", language, bindings, None);
    choose_source.add_css_class("secondary");
    source_row.append(&source_label);
    source_row.append(&choose_source);
    card.append(&source_row);

    let format_row = labeled_row("format_label", language, bindings);
    let format = gtk::ComboBoxText::new();
    bind_conversion_format_options(&format, presets, language, bindings);
    if !presets.is_empty() {
        format.set_active(Some(0));
    }
    format.set_hexpand(true);
    format_row.append(&format);
    card.append(&format_row);

    let output_folder = Rc::new(RefCell::new(None::<PathBuf>));
    let output_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let output_label = gtk::Label::new(None);
    output_label.add_css_class("muted");
    output_label.set_ellipsize(gtk::pango::EllipsizeMode::Middle);
    output_label.set_hexpand(true);
    output_label.set_halign(gtk::Align::Start);
    bind_path_label(
        &output_label,
        "folder_none",
        &output_folder,
        language,
        bindings,
    );
    let choose_output = localized_button("choose_folder", language, bindings, None);
    choose_output.add_css_class("secondary");
    output_row.append(&output_label);
    output_row.append(&choose_output);
    card.append(&output_row);

    let action_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let start = localized_button("start_conversion", language, bindings, None);
    start.add_css_class("action");
    let cancel = localized_button("cancel_job", language, bindings, None);
    cancel.add_css_class("secondary");
    cancel.set_sensitive(false);
    action_row.append(&start);
    action_row.append(&cancel);
    card.append(&action_row);
    let progress = gtk::ProgressBar::new();
    progress.set_show_text(true);
    card.append(&progress);
    let status = localized_label(
        if presets.is_empty() {
            "convert_error_ffmpeg"
        } else {
            "status_ready_convert"
        },
        language,
        bindings,
    );
    status.add_css_class("muted");
    status.set_wrap(true);
    status.set_halign(gtk::Align::Start);
    card.append(&status);
    if presets.is_empty() {
        start.set_sensitive(false);
    }
    body.append(&card);

    choose_source.connect_clicked({
        let parent = window.clone().upcast::<gtk::Window>();
        let selected_source = selected_source.clone();
        let source_label = source_label.clone();
        let language = language.clone();
        move |_| {
            choose_path(
                &parent,
                gtk::FileChooserAction::Open,
                &i18n::translate(&language.borrow(), "choose_source"),
                &language,
                {
                    let selected_source = selected_source.clone();
                    let source_label = source_label.clone();
                    move |path| {
                        source_label.set_text(&path.display().to_string());
                        *selected_source.borrow_mut() = Some(path);
                    }
                },
            );
        }
    });
    choose_output.connect_clicked({
        let parent = window.clone().upcast::<gtk::Window>();
        let output_folder = output_folder.clone();
        let output_label = output_label.clone();
        let language = language.clone();
        move |_| {
            choose_path(
                &parent,
                gtk::FileChooserAction::SelectFolder,
                &i18n::translate(&language.borrow(), "choose_folder"),
                &language,
                {
                    let output_folder = output_folder.clone();
                    let output_label = output_label.clone();
                    move |path| {
                        output_label.set_text(&path.display().to_string());
                        *output_folder.borrow_mut() = Some(path);
                    }
                },
            );
        }
    });
    start.connect_clicked({
        let selected_source = selected_source.clone();
        let output_folder = output_folder.clone();
        let format = format.clone();
        let status = status.clone();
        let progress = progress.clone();
        let activity = activity.clone();
        let language = language.clone();
        let cancel = cancel.clone();
        let presets = presets.to_vec();
        move |_| {
            if activity.running.get() {
                return;
            }
            let Some(source) = selected_source.borrow().clone() else {
                status.set_text(&i18n::translate(&language.borrow(), "convert_error_file"));
                return;
            };
            let Some(folder) = output_folder.borrow().clone() else {
                status.set_text(&i18n::translate(&language.borrow(), "convert_error_folder"));
                return;
            };
            let selected_key = format.active_id().map(|s| s.to_string());
            let Some(preset) = presets
                .iter()
                .find(|preset| Some(preset.key) == selected_key.as_deref())
                .cloned()
            else {
                status.set_text(&i18n::translate(&language.borrow(), "convert_error_ffmpeg"));
                return;
            };
            let control = JobControl::default();
            let (sender, receiver) = mpsc::channel();
            activity.running.set(true);
            *activity.control.borrow_mut() = Some(control.clone());
            status.set_text(&i18n::translate(&language.borrow(), "action_running"));
            progress.set_fraction(0.0);
            jobs::run_conversion(source, folder, preset, control.clone(), sender);
            watch_job(
                receiver,
                control,
                &activity,
                &cancel,
                &status,
                &progress,
                "conversion_complete",
                &language,
            );
        }
    });

    (scroll, start, cancel, status, progress)
}

fn build_about_page(
    language: &Rc<RefCell<String>>,
    bindings: &TextBindings,
) -> gtk::ScrolledWindow {
    let (scroll, body) = make_page("about_title", "about_donate_title", language, bindings);
    let card = card_box();
    let picture_path = resource_path("donation-qr.png");
    let qr = gtk::Picture::for_filename(picture_path);
    qr.set_content_fit(gtk::ContentFit::Contain);
    qr.set_can_shrink(true);
    qr.set_size_request(255, 294);
    qr.add_css_class("qr");
    qr.set_halign(gtk::Align::Center);
    card.append(&qr);

    let account = gtk::Label::new(Some(
        "ธนาคาร กรุงไทย\nนาย ธรรมสรณ์ มุสิกพันธ์\nเลขที่บัญชี : 876-0-65006-0",
    ));
    account.set_justify(gtk::Justification::Center);
    account.set_halign(gtk::Align::Center);
    account.set_selectable(true);
    account.set_margin_top(10);
    card.append(&account);
    let stripe = gtk::LinkButton::with_label(
        "https://buy.stripe.com/bJe00b13Z3hm16tgk54ko05",
        "Stripe Donate : https://buy.stripe.com/bJe00b13Z3hm16tgk54ko05",
    );
    stripe.set_halign(gtk::Align::Center);
    card.append(&stripe);
    let bitcoin = gtk::Label::new(Some(
        "Bitcoin (BTC) : bc1q9vyeatst52eef7mv6fp2dpalxc6qwt9aug5rlt",
    ));
    bitcoin.set_selectable(true);
    bitcoin.set_halign(gtk::Align::Center);
    bitcoin.set_wrap(true);
    card.append(&bitcoin);
    body.append(&card);
    scroll
}

fn make_page(
    title_key: &str,
    subtitle_key: &str,
    language: &Rc<RefCell<String>>,
    bindings: &TextBindings,
) -> (gtk::ScrolledWindow, gtk::Box) {
    let scroll = gtk::ScrolledWindow::new();
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    scroll.set_hexpand(true);
    scroll.set_vexpand(true);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 14);
    body.set_margin_top(28);
    body.set_margin_bottom(30);
    body.set_margin_start(32);
    body.set_margin_end(32);
    let title = localized_label(title_key, language, bindings);
    title.add_css_class("page-title");
    title.set_halign(gtk::Align::Start);
    body.append(&title);
    let subtitle = localized_label(subtitle_key, language, bindings);
    subtitle.add_css_class("page-subtitle");
    subtitle.set_halign(gtk::Align::Start);
    subtitle.set_wrap(true);
    body.append(&subtitle);
    let divider = gtk::Separator::new(gtk::Orientation::Horizontal);
    body.append(&divider);
    scroll.set_child(Some(&body));
    (scroll, body)
}

fn card_box() -> gtk::Box {
    let card = gtk::Box::new(gtk::Orientation::Vertical, 12);
    card.add_css_class("card");
    card
}

fn clear_list_box(list: &gtk::ListBox) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
}

fn labeled_row(key: &str, language: &Rc<RefCell<String>>, bindings: &TextBindings) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let label = localized_label(key, language, bindings);
    label.add_css_class("muted");
    label.set_width_chars(14);
    label.set_halign(gtk::Align::Start);
    row.append(&label);
    row
}

fn bind_download_format_options(
    combo: &gtk::ComboBoxText,
    language: &Rc<RefCell<String>>,
    bindings: &TextBindings,
) {
    let combo = combo.clone();
    let language = language.clone();
    bindings.borrow_mut().push((
        "__download_format_options".to_owned(),
        Rc::new(move |_| {
            let selected = combo.active_id().map(|id| id.to_string());
            combo.remove_all();
            for (code, key) in [
                ("mp4", "format_mp4"),
                ("m4a", "format_m4a"),
                ("flac", "format_flac"),
            ] {
                combo.append(Some(code), &i18n::translate(&language.borrow(), key));
            }
            combo.set_active_id(selected.as_deref().or(Some("mp4")));
        }),
    ));
}

fn bind_conversion_format_options(
    combo: &gtk::ComboBoxText,
    presets: &[ConversionPreset],
    language: &Rc<RefCell<String>>,
    bindings: &TextBindings,
) {
    let combo = combo.clone();
    let presets = presets.to_vec();
    let language = language.clone();
    let refresh = Rc::new(move || {
        let selected = combo.active_id().map(|id| id.to_string());
        combo.remove_all();
        for preset in &presets {
            let category = i18n::translate(&language.borrow(), preset.category);
            let category = category
                .strip_suffix(" MP4")
                .or_else(|| category.strip_suffix(" M4A"))
                .unwrap_or(&category);
            let suffix = preset
                .label
                .split_once('·')
                .map(|(_, suffix)| suffix.trim())
                .unwrap_or(preset.key);
            combo.append(Some(preset.key), &format!("{category} · {suffix}"));
        }
        if !presets.is_empty() {
            combo.set_active_id(selected.as_deref().or(Some(presets[0].key)));
        }
    });
    refresh();
    bindings.borrow_mut().push((
        "__conversion_format_options".to_owned(),
        Rc::new(move |_| refresh()),
    ));
}

fn bind_path_label(
    label: &gtk::Label,
    key: &str,
    path: &Rc<RefCell<Option<PathBuf>>>,
    language: &Rc<RefCell<String>>,
    bindings: &TextBindings,
) {
    label.set_text(&i18n::translate(&language.borrow(), key));
    let label = label.clone();
    let path = path.clone();
    let key = key.to_owned();
    bindings.borrow_mut().push((
        key.clone(),
        Rc::new(move |translated| {
            let current = path.borrow();
            if let Some(path) = current.as_ref() {
                label.set_text(&path.display().to_string());
            } else {
                label.set_text(translated);
            }
        }),
    ));
}

fn bind_entry_placeholder(
    entry: &gtk::Entry,
    key: &str,
    language: &Rc<RefCell<String>>,
    bindings: &TextBindings,
) {
    let entry = entry.clone();
    let key = key.to_owned();
    entry.set_placeholder_text(Some(&i18n::translate(&language.borrow(), &key)));
    bindings.borrow_mut().push((
        key.clone(),
        Rc::new(move |translated| entry.set_placeholder_text(Some(translated))),
    ));
}

fn bind_distribution_labels(
    distro_label: &gtk::Label,
    manager_label: &gtk::Label,
    distro: &Rc<RefCell<Option<linux::Distribution>>>,
    language: &Rc<RefCell<String>>,
    bindings: &TextBindings,
) {
    let distro_label = distro_label.clone();
    let manager_label = manager_label.clone();
    let distro = distro.clone();
    let language = language.clone();
    bindings.borrow_mut().push((
        "__distribution_labels".to_owned(),
        Rc::new(move |_| {
            let language = language.borrow();
            if let Some(distribution) = distro.borrow().as_ref() {
                distro_label.set_text(&distribution.pretty_name);
                if let Some(manager) = distribution.manager {
                    manager_label.set_text(&format!(
                        "{}: {}",
                        i18n::translate(&language, "package_manager_label"),
                        manager.label()
                    ));
                } else {
                    manager_label.set_text(&i18n::translate(&language, "action_unsupported"));
                }
            } else {
                distro_label.set_text(&i18n::translate(&language, "distro_detecting"));
                manager_label.set_text(&i18n::translate(&language, "package_manager_detecting"));
            }
        }),
    ));
}

fn localized_label(
    key: &str,
    language: &Rc<RefCell<String>>,
    bindings: &TextBindings,
) -> gtk::Label {
    let label = gtk::Label::new(Some(&i18n::translate(&language.borrow(), key)));
    let label_clone = label.clone();
    let key = key.to_owned();
    bindings
        .borrow_mut()
        .push((key.clone(), Rc::new(move |text| label_clone.set_text(text))));
    label
}

fn localized_button(
    key: &str,
    language: &Rc<RefCell<String>>,
    bindings: &TextBindings,
    symbol: Option<&str>,
) -> gtk::Button {
    let button = gtk::Button::with_label(&i18n::translate(&language.borrow(), key));
    bind_button(&button, key, language, bindings, symbol);
    button
}

fn bind_toggle_button(
    button: &gtk::ToggleButton,
    key: &str,
    language: &Rc<RefCell<String>>,
    bindings: &TextBindings,
    symbol: Option<&str>,
) {
    let initial = i18n::translate(&language.borrow(), key);
    button.set_label(
        &symbol
            .map(|s| format!("{s}   {initial}"))
            .unwrap_or(initial),
    );
    let button = button.clone();
    let key = key.to_owned();
    let symbol = symbol.map(str::to_owned);
    bindings.borrow_mut().push((
        key,
        Rc::new(move |text| {
            button.set_label(
                &symbol
                    .as_ref()
                    .map(|s| format!("{s}   {text}"))
                    .unwrap_or_else(|| text.to_owned()),
            )
        }),
    ));
}

fn bind_button(
    button: &gtk::Button,
    key: &str,
    language: &Rc<RefCell<String>>,
    bindings: &TextBindings,
    symbol: Option<&str>,
) {
    let initial = i18n::translate(&language.borrow(), key);
    button.set_label(
        &symbol
            .map(|s| format!("{s}   {initial}"))
            .unwrap_or(initial),
    );
    let button = button.clone();
    let key = key.to_owned();
    let symbol = symbol.map(str::to_owned);
    bindings.borrow_mut().push((
        key,
        Rc::new(move |text| {
            button.set_label(
                &symbol
                    .as_ref()
                    .map(|s| format!("{s}   {text}"))
                    .unwrap_or_else(|| text.to_owned()),
            )
        }),
    ));
}

fn connect_distro_detection(
    distro: &Rc<RefCell<Option<linux::Distribution>>>,
    distro_label: &gtk::Label,
    manager_label: &gtk::Label,
    wine_button: &gtk::Button,
    language: &Rc<RefCell<String>>,
) {
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let _ = sender.send(linux::read_host_os_release());
    });
    let distro = distro.clone();
    let distro_label = distro_label.clone();
    let manager_label = manager_label.clone();
    let wine_button = wine_button.clone();
    let language = language.clone();
    glib::timeout_add_local(Duration::from_millis(80), move || {
        match receiver.try_recv() {
            Ok(Ok(result)) => {
                let manager = result.manager;
                distro_label.set_text(&result.pretty_name);
                if let Some(manager) = manager {
                    manager_label.set_text(&format!(
                        "{}: {}",
                        i18n::translate(&language.borrow(), "package_manager_label"),
                        manager.label()
                    ));
                    wine_button.set_sensitive(true);
                } else {
                    manager_label
                        .set_text(&i18n::translate(&language.borrow(), "action_unsupported"));
                    wine_button.set_sensitive(false);
                }
                *distro.borrow_mut() = Some(result);
                glib::ControlFlow::Break
            }
            Ok(Err(error)) => {
                distro_label.set_text(&i18n::translate(&language.borrow(), "distro_label"));
                manager_label.set_text(&error);
                wine_button.set_sensitive(false);
                glib::ControlFlow::Break
            }
            Err(TryRecvError::Disconnected) => glib::ControlFlow::Break,
            Err(TryRecvError::Empty) => glib::ControlFlow::Continue,
        }
    });
}

fn run_action<F>(
    busy: &Rc<Cell<bool>>,
    status: &gtk::Label,
    language: &Rc<RefCell<String>>,
    operation: F,
) where
    F: FnOnce() -> Result<String, String> + Send + 'static,
{
    if busy.replace(true) {
        return;
    }
    status.set_text(&i18n::translate(&language.borrow(), "action_running"));
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let _ = sender.send(operation());
    });
    glib::timeout_add_local(Duration::from_millis(100), {
        let busy = busy.clone();
        let status = status.clone();
        let language = language.clone();
        move || match receiver.try_recv() {
            Ok(Ok(message)) => {
                let message = if message.trim().is_empty() {
                    i18n::translate(&language.borrow(), "action_done")
                } else {
                    message
                };
                status.set_text(&message);
                busy.set(false);
                glib::ControlFlow::Break
            }
            Ok(Err(error)) => {
                status.set_text(&format!(
                    "{}: {}",
                    i18n::translate(&language.borrow(), "action_failed"),
                    error
                        .lines()
                        .rev()
                        .find(|line| !line.trim().is_empty())
                        .unwrap_or(&error)
                ));
                busy.set(false);
                glib::ControlFlow::Break
            }
            Err(TryRecvError::Disconnected) => {
                status.set_text(&i18n::translate(&language.borrow(), "action_failed"));
                busy.set(false);
                glib::ControlFlow::Break
            }
            Err(TryRecvError::Empty) => glib::ControlFlow::Continue,
        }
    });
}

fn apply_keyboard_shortcut(
    busy: &Rc<Cell<bool>>,
    action_status: &gtk::Label,
    shortcut_status: &gtk::Label,
    language: &Rc<RefCell<String>>,
    mode: &Rc<RefCell<LanguageShortcut>>,
    accelerator: Option<String>,
    next_mode: LanguageShortcut,
) {
    if busy.replace(true) {
        return;
    }
    action_status.set_text(&i18n::translate(&language.borrow(), "action_running"));
    let saved_backup = load_keyboard_shortcut_backup();
    let (sender, receiver) = mpsc::channel();
    thread::spawn(move || {
        let result: Result<_, String> = (|| match accelerator {
            Some(accelerator) => {
                let backup = match saved_backup {
                    Some(backup) => Ok(backup),
                    None => linux::read_keyboard_shortcut_backup(),
                }?;
                let message = linux::set_keyboard_language_shortcut(&backup, &accelerator)?;
                Ok((Some(backup), next_mode, message))
            }
            None => match saved_backup {
                Some(backup) => {
                    let message = linux::restore_keyboard_language_shortcut(&backup)?;
                    Ok((None, LanguageShortcut::Manual, message))
                }
                None => Ok((None, LanguageShortcut::Manual, String::new())),
            },
        })();
        let _ = sender.send(result);
    });
    glib::timeout_add_local(Duration::from_millis(100), {
        let busy = busy.clone();
        let action_status = action_status.clone();
        let shortcut_status = shortcut_status.clone();
        let language = language.clone();
        let mode = mode.clone();
        move || match receiver.try_recv() {
            Ok(Ok((backup, next_mode, message))) => {
                save_keyboard_shortcut_backup(backup.as_ref());
                *mode.borrow_mut() = next_mode;
                save_language_shortcut(&mode.borrow());
                update_language_shortcut_status(&shortcut_status, &language, &mode);
                if message.is_empty() {
                    action_status.set_text(&i18n::translate(
                        &language.borrow(),
                        "shortcut_already_default",
                    ));
                } else {
                    action_status.set_text(&message);
                }
                busy.set(false);
                glib::ControlFlow::Break
            }
            Ok(Err(error)) => {
                action_status.set_text(&format!(
                    "{}: {}",
                    i18n::translate(&language.borrow(), "action_failed"),
                    error
                ));
                busy.set(false);
                glib::ControlFlow::Break
            }
            Err(TryRecvError::Disconnected) => {
                action_status.set_text(&i18n::translate(&language.borrow(), "action_failed"));
                busy.set(false);
                glib::ControlFlow::Break
            }
            Err(TryRecvError::Empty) => glib::ControlFlow::Continue,
        }
    });
}

fn confirm_operation<F>(
    window: &gtk::ApplicationWindow,
    busy: &Rc<Cell<bool>>,
    status: &gtk::Label,
    language: &Rc<RefCell<String>>,
    title: String,
    detail: String,
    accept_label: String,
    operation: F,
) where
    F: FnOnce() -> Result<String, String> + Send + 'static,
{
    if busy.get() {
        return;
    }
    let dialog = gtk::MessageDialog::builder()
        .transient_for(window)
        .modal(true)
        .message_type(gtk::MessageType::Warning)
        .buttons(gtk::ButtonsType::None)
        .text(title)
        .secondary_text(detail)
        .build();
    dialog.add_button(
        &i18n::translate(&language.borrow(), "cancel_job"),
        gtk::ResponseType::Cancel,
    );
    dialog.add_button(&accept_label, gtk::ResponseType::Accept);
    dialog.set_default_response(gtk::ResponseType::Cancel);
    dialog.connect_response({
        let busy = busy.clone();
        let status = status.clone();
        let language = language.clone();
        let operation: Rc<RefCell<Option<F>>> = Rc::new(RefCell::new(Some(operation)));
        move |dialog, response| {
            if response == gtk::ResponseType::Accept {
                if let Some(operation) = operation.borrow_mut().take() {
                    run_action(&busy, &status, &language, operation);
                }
            }
            dialog.close();
        }
    });
    dialog.present();
}

fn parse_clock_time(value: &str) -> Option<String> {
    let (hour, minute) = value.trim().split_once(':')?;
    if hour.is_empty()
        || minute.is_empty()
        || !hour.chars().all(|character| character.is_ascii_digit())
        || !minute.chars().all(|character| character.is_ascii_digit())
    {
        return None;
    }
    let hour = hour.parse::<u32>().ok()?;
    let minute = minute.parse::<u32>().ok()?;
    (hour < 24 && minute < 60).then(|| format!("{hour:02}:{minute:02}"))
}

fn bind_delay_units(
    combo: &gtk::ComboBoxText,
    language: &Rc<RefCell<String>>,
    bindings: &TextBindings,
) {
    let combo = combo.clone();
    let language = language.clone();
    bindings.borrow_mut().push((
        "__shutdown_delay_units".to_owned(),
        Rc::new(move |_| {
            let selected = combo.active_id().map(|id| id.to_string());
            combo.remove_all();
            combo.append(
                Some("minutes"),
                &i18n::translate(&language.borrow(), "minutes"),
            );
            combo.append(Some("hours"), &i18n::translate(&language.borrow(), "hours"));
            combo.set_active_id(selected.as_deref().or(Some("minutes")));
        }),
    ));
}

fn bind_language_shortcut_status(
    label: &gtk::Label,
    language: &Rc<RefCell<String>>,
    mode: &Rc<RefCell<LanguageShortcut>>,
    bindings: &TextBindings,
) {
    update_language_shortcut_status(label, language, mode);
    let label = label.clone();
    let language = language.clone();
    let mode = mode.clone();
    bindings.borrow_mut().push((
        "__language_shortcut_status".to_owned(),
        Rc::new(move |_| update_language_shortcut_status(&label, &language, &mode)),
    ));
}

fn update_language_shortcut_status(
    label: &gtk::Label,
    language: &Rc<RefCell<String>>,
    mode: &Rc<RefCell<LanguageShortcut>>,
) {
    let language = language.borrow();
    let text = match &*mode.borrow() {
        LanguageShortcut::Manual => i18n::translate(&language, "shortcut_status_manual"),
        LanguageShortcut::Grave => i18n::translate(&language, "shortcut_status_grave"),
        LanguageShortcut::Custom(accelerator) => {
            let display = gtk::accelerator_parse(accelerator.as_str())
                .map(|(key, modifiers)| gtk::accelerator_get_label(key, modifiers).to_string())
                .unwrap_or_else(|| accelerator.clone());
            format!(
                "{}: {display}",
                i18n::translate(&language, "shortcut_status_custom")
            )
        }
    };
    label.set_text(&text);
}

fn capture_language_shortcut(
    parent: &gtk::ApplicationWindow,
    language: &Rc<RefCell<String>>,
    mode: &Rc<RefCell<LanguageShortcut>>,
    status: &gtk::Label,
    busy: &Rc<Cell<bool>>,
    action_status: &gtk::Label,
) {
    let dialog = gtk::Window::builder()
        .title(i18n::translate(
            &language.borrow(),
            "shortcut_capture_title",
        ))
        .transient_for(parent)
        .modal(true)
        .default_width(420)
        .default_height(150)
        .build();
    let content = gtk::Box::new(gtk::Orientation::Vertical, 14);
    content.set_margin_top(20);
    content.set_margin_bottom(20);
    content.set_margin_start(20);
    content.set_margin_end(20);
    let prompt = gtk::Label::new(Some(&i18n::translate(
        &language.borrow(),
        "shortcut_capture_prompt",
    )));
    prompt.set_wrap(true);
    content.append(&prompt);
    let cancel = gtk::Button::with_label(&i18n::translate(&language.borrow(), "cancel_job"));
    cancel.connect_clicked({
        let dialog = dialog.clone();
        move |_| dialog.close()
    });
    content.append(&cancel);
    dialog.set_child(Some(&content));

    let controller = gtk::EventControllerKey::new();
    controller.set_propagation_phase(gtk::PropagationPhase::Capture);
    let dialog_for_key = dialog.clone();
    let language_for_key = language.clone();
    let mode_for_key = mode.clone();
    let status_for_key = status.clone();
    let action_status_for_key = action_status.clone();
    let busy_for_key = busy.clone();
    let prompt_for_key = prompt.clone();
    controller.connect_key_pressed(move |_, key, _, state| {
        if key == gtk::gdk::Key::Escape {
            dialog_for_key.close();
            return glib::Propagation::Stop;
        }
        let modifiers = state
            & (gtk::gdk::ModifierType::CONTROL_MASK
                | gtk::gdk::ModifierType::ALT_MASK
                | gtk::gdk::ModifierType::SHIFT_MASK
                | gtk::gdk::ModifierType::SUPER_MASK
                | gtk::gdk::ModifierType::META_MASK);
        let required = gtk::gdk::ModifierType::CONTROL_MASK
            | gtk::gdk::ModifierType::ALT_MASK
            | gtk::gdk::ModifierType::SUPER_MASK;
        let accelerator = if matches!(
            key,
            gtk::gdk::Key::Control_L
                | gtk::gdk::Key::Control_R
                | gtk::gdk::Key::Alt_L
                | gtk::gdk::Key::Alt_R
                | gtk::gdk::Key::Shift_L
                | gtk::gdk::Key::Shift_R
                | gtk::gdk::Key::Super_L
                | gtk::gdk::Key::Super_R
                | gtk::gdk::Key::Meta_L
                | gtk::gdk::Key::Meta_R
        ) {
            prompt_for_key.set_text(&i18n::translate(
                &language_for_key.borrow(),
                "shortcut_capture_modifier_required",
            ));
            return glib::Propagation::Stop;
        } else {
            if !modifiers.intersects(required) || !gtk::accelerator_valid(key, modifiers) {
                prompt_for_key.set_text(&i18n::translate(
                    &language_for_key.borrow(),
                    "shortcut_capture_modifier_required",
                ));
                return glib::Propagation::Stop;
            }
            gtk::accelerator_name(key, modifiers).to_string()
        };
        apply_keyboard_shortcut(
            &busy_for_key,
            &action_status_for_key,
            &status_for_key,
            &language_for_key,
            &mode_for_key,
            Some(accelerator.clone()),
            LanguageShortcut::Custom(accelerator),
        );
        dialog_for_key.close();
        glib::Propagation::Stop
    });
    dialog.add_controller(controller);
    dialog.present();
}

fn choose_executable<F>(parent: &gtk::ApplicationWindow, language: &Rc<RefCell<String>>, on_path: F)
where
    F: Fn(PathBuf) + 'static,
{
    let dialog = gtk::FileChooserNative::new(
        Some(&i18n::translate(&language.borrow(), "open_windows_program")),
        Some(parent),
        gtk::FileChooserAction::Open,
        Some(&i18n::translate(&language.borrow(), "choose_source")),
        Some(&i18n::translate(&language.borrow(), "cancel_job")),
    );
    let filter = gtk::FileFilter::new();
    filter.set_name(Some(&i18n::translate(
        &language.borrow(),
        "windows_program_filter",
    )));
    filter.add_pattern("*.exe");
    filter.add_pattern("*.EXE");
    dialog.add_filter(&filter);
    dialog.connect_response(move |dialog, response| {
        if response == gtk::ResponseType::Accept {
            if let Some(path) = dialog.file().and_then(|file| file.path()) {
                on_path(path);
            }
        }
        dialog.destroy();
    });
    dialog.show();
}

fn connect_job_buttons(
    activity: &Rc<Activity>,
    start: &gtk::Button,
    cancel: &gtk::Button,
    status: &gtk::Label,
    progress: &gtk::ProgressBar,
    language: &Rc<RefCell<String>>,
) {
    cancel.connect_clicked({
        let activity = activity.clone();
        let status = status.clone();
        let language = language.clone();
        move |_| {
            if let Some(control) = activity.control.borrow().as_ref() {
                control.cancel();
                status.set_text(&i18n::translate(&language.borrow(), "status_cancelling"));
            }
        }
    });
    let _ = start;
    let _ = progress;
}

fn watch_job(
    receiver: mpsc::Receiver<JobEvent>,
    control: JobControl,
    activity: &Rc<Activity>,
    cancel: &gtk::Button,
    status: &gtk::Label,
    progress: &gtk::ProgressBar,
    done_message: &'static str,
    language: &Rc<RefCell<String>>,
) {
    let activity = activity.clone();
    let status = status.clone();
    let progress = progress.clone();
    let cancel = cancel.clone();
    let language = language.clone();
    cancel.set_sensitive(true);
    for button in activity.start_buttons.borrow().iter() {
        button.set_sensitive(false);
    }
    glib::timeout_add_local(Duration::from_millis(80), move || {
        match receiver.try_recv() {
            Ok(JobEvent::Progress(percent, message)) => {
                if percent > 0.0 {
                    progress.set_fraction(percent / 100.0);
                } else {
                    progress.pulse();
                }
                progress.set_text(Some(&message));
                status.set_text(&message);
                glib::ControlFlow::Continue
            }
            Ok(JobEvent::Finished(message)) => {
                progress.set_fraction(1.0);
                let label = i18n::translate(&language.borrow(), done_message);
                progress.set_text(Some(&label));
                if done_message == "recovery_finished" {
                    status.set_text(&format!("{label}: {message}"));
                } else {
                    status.set_text(&label);
                }
                finish_activity(&activity, &control);
                cancel.set_sensitive(false);
                glib::ControlFlow::Break
            }
            Ok(JobEvent::Failed(error)) => {
                status.set_text(&error);
                progress.set_fraction(0.0);
                progress.set_text(Some(&i18n::translate(&language.borrow(), "status_failed")));
                finish_activity(&activity, &control);
                cancel.set_sensitive(false);
                glib::ControlFlow::Break
            }
            Ok(JobEvent::Cancelled) => {
                status.set_text(&i18n::translate(&language.borrow(), "status_cancelled"));
                progress.set_fraction(0.0);
                progress.set_text(Some(&i18n::translate(
                    &language.borrow(),
                    "status_cancelled",
                )));
                finish_activity(&activity, &control);
                cancel.set_sensitive(false);
                glib::ControlFlow::Break
            }
            Err(TryRecvError::Disconnected) => {
                status.set_text(&i18n::translate(&language.borrow(), "job_unexpected_stop"));
                finish_activity(&activity, &control);
                cancel.set_sensitive(false);
                glib::ControlFlow::Break
            }
            Err(TryRecvError::Empty) => {
                progress.pulse();
                glib::ControlFlow::Continue
            }
        }
    });
}

fn finish_activity(activity: &Activity, control: &JobControl) {
    activity.running.set(false);
    if activity
        .control
        .borrow()
        .as_ref()
        .is_some_and(|active| Arc::ptr_eq(&active.child, &control.child))
    {
        *activity.control.borrow_mut() = None;
    }
    for button in activity.start_buttons.borrow().iter() {
        button.set_sensitive(true);
    }
}

fn choose_path<F>(
    parent: &gtk::Window,
    action: gtk::FileChooserAction,
    title: &str,
    language: &Rc<RefCell<String>>,
    on_path: F,
) where
    F: Fn(PathBuf) + 'static,
{
    let dialog = gtk::FileChooserNative::new(
        Some(title),
        Some(parent),
        action,
        Some(&i18n::translate(&language.borrow(), "select_button")),
        Some(&i18n::translate(&language.borrow(), "cancel_job")),
    );
    dialog.connect_response(move |dialog, response| {
        if response == gtk::ResponseType::Accept {
            if let Some(path) = dialog.file().and_then(|file| file.path()) {
                on_path(path);
            }
        }
        dialog.destroy();
    });
    dialog.show();
}

fn resource_path(name: &str) -> PathBuf {
    let installed = PathBuf::from("/app/share/geng-ultimate").join(name);
    if installed.exists() {
        installed
    } else {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("assets")
            .join(name)
    }
}

fn language_settings_path() -> PathBuf {
    if let Some(config) = std::env::var_os("XDG_CONFIG_HOME") {
        return PathBuf::from(config)
            .join("Geng-Ultimate")
            .join("settings.json");
    }
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
        .join(".config")
        .join("Geng-Ultimate")
        .join("settings.json")
}

fn load_language() -> String {
    let settings = load_app_settings();
    let Some(language) = settings.get("language").and_then(serde_json::Value::as_str) else {
        return "en-US".to_owned();
    };
    if i18n::LANGUAGES.iter().any(|(code, _)| *code == language) {
        language.to_owned()
    } else {
        "en-US".to_owned()
    }
}

fn load_language_shortcut() -> LanguageShortcut {
    let settings = load_app_settings();
    match settings
        .get("language_shortcut")
        .and_then(serde_json::Value::as_str)
    {
        Some("grave") => LanguageShortcut::Grave,
        Some("custom") => settings
            .get("language_shortcut_accelerator")
            .and_then(serde_json::Value::as_str)
            .filter(|accelerator| !accelerator.is_empty())
            .map(|accelerator| LanguageShortcut::Custom(accelerator.to_owned()))
            .unwrap_or(LanguageShortcut::Manual),
        _ => LanguageShortcut::Manual,
    }
}

fn load_keyboard_shortcut_backup() -> Option<linux::KeyboardShortcutBackup> {
    let settings = load_app_settings();
    Some(linux::KeyboardShortcutBackup {
        backend: settings
            .get("keyboard_shortcut_backend")?
            .as_str()?
            .to_owned(),
        original_value: settings
            .get("keyboard_shortcut_original")?
            .as_str()?
            .to_owned(),
        custom_id: settings
            .get("keyboard_shortcut_custom_id")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned),
        original_custom_name: settings
            .get("keyboard_shortcut_custom_name")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned),
        original_custom_command: settings
            .get("keyboard_shortcut_custom_command")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned),
        original_custom_binding: settings
            .get("keyboard_shortcut_custom_binding")
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned),
    })
}

fn save_language(language: &str) {
    update_app_settings(|settings| {
        settings.insert(
            "language".to_owned(),
            serde_json::Value::String(language.to_owned()),
        );
    });
}

fn save_language_shortcut(mode: &LanguageShortcut) {
    let (selection, accelerator) = match mode {
        LanguageShortcut::Manual => ("manual", ""),
        LanguageShortcut::Grave => ("grave", ""),
        LanguageShortcut::Custom(accelerator) => ("custom", accelerator.as_str()),
    };
    update_app_settings(|settings| {
        settings.insert(
            "language_shortcut".to_owned(),
            serde_json::Value::String(selection.to_owned()),
        );
        settings.insert(
            "language_shortcut_accelerator".to_owned(),
            serde_json::Value::String(accelerator.to_owned()),
        );
    });
}

fn save_keyboard_shortcut_backup(backup: Option<&linux::KeyboardShortcutBackup>) {
    update_app_settings(|settings| {
        if let Some(backup) = backup {
            settings.insert(
                "keyboard_shortcut_backend".to_owned(),
                serde_json::Value::String(backup.backend.clone()),
            );
            settings.insert(
                "keyboard_shortcut_original".to_owned(),
                serde_json::Value::String(backup.original_value.clone()),
            );
            for (key, value) in [
                ("keyboard_shortcut_custom_id", backup.custom_id.as_deref()),
                (
                    "keyboard_shortcut_custom_name",
                    backup.original_custom_name.as_deref(),
                ),
                (
                    "keyboard_shortcut_custom_command",
                    backup.original_custom_command.as_deref(),
                ),
                (
                    "keyboard_shortcut_custom_binding",
                    backup.original_custom_binding.as_deref(),
                ),
            ] {
                if let Some(value) = value {
                    settings.insert(key.to_owned(), serde_json::Value::String(value.to_owned()));
                } else {
                    settings.remove(key);
                }
            }
        } else {
            settings.remove("keyboard_shortcut_backend");
            settings.remove("keyboard_shortcut_original");
            settings.remove("keyboard_shortcut_custom_id");
            settings.remove("keyboard_shortcut_custom_name");
            settings.remove("keyboard_shortcut_custom_command");
            settings.remove("keyboard_shortcut_custom_binding");
        }
    });
}

fn load_app_settings() -> serde_json::Value {
    fs::read_to_string(language_settings_path())
        .ok()
        .and_then(|contents| serde_json::from_str(&contents).ok())
        .filter(serde_json::Value::is_object)
        .unwrap_or_else(|| serde_json::Value::Object(serde_json::Map::new()))
}

fn update_app_settings(update: impl FnOnce(&mut serde_json::Map<String, serde_json::Value>)) {
    let path = language_settings_path();
    let Some(parent) = path.parent() else { return };
    if fs::create_dir_all(parent).is_err() {
        return;
    }
    let mut value = load_app_settings();
    let Some(settings) = value.as_object_mut() else {
        return;
    };
    update(settings);
    let Ok(serialized) = serde_json::to_vec(&value) else {
        return;
    };
    let temp = path.with_extension("json.tmp");
    if fs::write(&temp, serialized).is_ok() {
        let _ = fs::rename(temp, path);
    }
}

use std::sync::Arc;

#[cfg(test)]
mod shortcut_tests {
    use super::{gtk, is_url_menu_toggle_shortcut};

    #[test]
    fn url_menu_shortcut_accepts_ctrl_two_and_ctrl_numpad_two() {
        let control = gtk::gdk::ModifierType::CONTROL_MASK;
        assert!(is_url_menu_toggle_shortcut(gtk::gdk::Key::_2, control));
        assert!(is_url_menu_toggle_shortcut(gtk::gdk::Key::KP_2, control));
    }

    #[test]
    fn url_menu_shortcut_rejects_other_keys_and_modifier_combinations() {
        let control = gtk::gdk::ModifierType::CONTROL_MASK;
        assert!(!is_url_menu_toggle_shortcut(gtk::gdk::Key::Escape, control));
        assert!(!is_url_menu_toggle_shortcut(
            gtk::gdk::Key::_2,
            gtk::gdk::ModifierType::empty()
        ));
        assert!(!is_url_menu_toggle_shortcut(
            gtk::gdk::Key::_2,
            control | gtk::gdk::ModifierType::ALT_MASK
        ));
    }
}

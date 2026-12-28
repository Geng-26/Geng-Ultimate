use glib::variant::{ObjectPath, ToVariant, Variant};
use gtk::gio;
use gtk::glib;
use gtk::prelude::*;
use gtk4 as gtk;
use std::collections::HashMap;
use std::io::Write;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

const APP_ID: &str = "io.github.gtzx26.GengUltimate";
const SERVICE: &str = "org.freedesktop.secrets";
const SERVICE_PATH: &str = "/org/freedesktop/secrets";
const SERVICE_INTERFACE: &str = "org.freedesktop.Secret.Service";
const PROMPT_INTERFACE: &str = "org.freedesktop.Secret.Prompt";

pub fn askpass_main() -> u8 {
    match obtain_password() {
        Ok(mut password) => {
            let stdout = std::io::stdout();
            let mut output = stdout.lock();
            let write_result = output
                .write_all(password.as_bytes())
                .and_then(|_| output.write_all(b"\n"))
                .and_then(|_| output.flush());
            clear_password(&mut password);
            if write_result.is_ok() {
                0
            } else {
                1
            }
        }
        Err(error) => {
            eprintln!("Geng-Ultimate administrator authentication failed: {error}");
            1
        }
    }
}

fn obtain_password() -> Result<String, String> {
    let bus = secret_bus().ok();
    let mut previous_error = None;

    if let Some(bus) = bus.as_ref() {
        if let Ok(Some(mut saved)) = lookup_password(bus) {
            if validate_sudo_password(&saved).is_ok() {
                return Ok(saved);
            }
            clear_password(&mut saved);
            previous_error = Some("รหัสผ่านที่บันทึกไว้ใช้ไม่ได้แล้ว กรุณาใส่รหัสปัจจุบัน".to_owned());
        }
    }

    loop {
        let Some(mut password) = prompt_password(previous_error.as_deref()) else {
            return Err("ผู้ใช้ยกเลิกการยืนยันสิทธิ์".to_owned());
        };
        if password.is_empty() {
            previous_error = Some("กรุณาใส่รหัสผ่าน Linux".to_owned());
            clear_password(&mut password);
            continue;
        }

        match validate_sudo_password(&password) {
            Ok(()) => {
                if let Some(bus) = bus.as_ref() {
                    if let Err(error) = store_password(bus, &password) {
                        show_store_warning(&error);
                    }
                } else {
                    show_store_warning("ไม่พบคลังรหัสผ่าน Secret Service ที่ปลอดภัยในเดสก์ท็อปนี้");
                }
                return Ok(password);
            }
            Err(_) => {
                clear_password(&mut password);
                previous_error = Some("รหัสผ่านไม่ถูกต้อง หรือบัญชีนี้ไม่มีสิทธิ์ sudo ลองอีกครั้ง".to_owned());
            }
        }
    }
}

fn validate_sudo_password(password: &str) -> Result<(), String> {
    let sudo = crate::linux::resolve_host_executable(&["sudo"])?;
    let mut command = host_command(&sudo, &["-S", "-v", "-p", ""]);
    command
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = command
        .spawn()
        .map_err(|error| format!("Could not start sudo: {error}"))?;
    let input_error = child.stdin.take().and_then(|mut stdin| {
        stdin
            .write_all(password.as_bytes())
            .and_then(|_| stdin.write_all(b"\n"))
            .err()
    });
    let status = child
        .wait()
        .map_err(|error| format!("Could not verify the administrator password: {error}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(input_error.map_or_else(
            || "sudo rejected the password".to_owned(),
            |error| format!("Could not provide the password to sudo: {error}"),
        ))
    }
}

fn host_command(program: &str, args: &[&str]) -> Command {
    if std::env::var_os("FLATPAK_ID").is_some() {
        let mut command = Command::new("flatpak-spawn");
        command.arg("--host").arg(program).args(args);
        command
    } else {
        let mut command = Command::new(program);
        command.args(args);
        command
    }
}

fn secret_bus() -> Result<gio::DBusConnection, String> {
    gio::bus_get_sync(gio::BusType::Session, None::<&gio::Cancellable>)
        .map_err(|error| format!("Could not connect to the desktop password store: {error}"))
}

fn lookup_password(bus: &gio::DBusConnection) -> Result<Option<String>, String> {
    let attributes = secret_attributes();
    let reply = call(
        bus,
        SERVICE_PATH,
        SERVICE_INTERFACE,
        "SearchItems",
        &(attributes).to_variant(),
    )?;
    let unlocked = reply
        .child_value(0)
        .get::<Vec<ObjectPath>>()
        .ok_or_else(|| "Secret Service returned invalid search results".to_owned())?;
    let locked = reply
        .child_value(1)
        .get::<Vec<ObjectPath>>()
        .ok_or_else(|| "Secret Service returned invalid locked results".to_owned())?;
    let mut matches = unlocked;
    if matches.is_empty() && !locked.is_empty() {
        unlock_items(bus, &locked)?;
        let reply = call(
            bus,
            SERVICE_PATH,
            SERVICE_INTERFACE,
            "SearchItems",
            &(secret_attributes()).to_variant(),
        )?;
        matches = reply
            .child_value(0)
            .get::<Vec<ObjectPath>>()
            .ok_or_else(|| "Secret Service returned invalid search results".to_owned())?;
    }
    let Some(item) = matches.first() else {
        return Ok(None);
    };

    let session = open_session(bus)?;
    let reply = call(
        bus,
        item.as_str(),
        "org.freedesktop.Secret.Item",
        "GetSecret",
        &(session).to_variant(),
    )?;
    let secret = reply.child_value(0);
    let bytes = secret
        .child_value(2)
        .get::<Vec<u8>>()
        .ok_or_else(|| "Secret Service returned invalid password data".to_owned())?;
    String::from_utf8(bytes)
        .map(Some)
        .map_err(|_| "The saved password is not valid UTF-8".to_owned())
}

fn store_password(bus: &gio::DBusConnection, password: &str) -> Result<(), String> {
    let alias = call(
        bus,
        SERVICE_PATH,
        SERVICE_INTERFACE,
        "ReadAlias",
        &("default",).to_variant(),
    )?;
    let collection: ObjectPath = alias
        .child_value(0)
        .get()
        .ok_or_else(|| "The desktop has no default password collection".to_owned())?;
    if collection.as_str() == "/" {
        return Err("The desktop has no unlocked default password collection".to_owned());
    }

    let session = open_session(bus)?;
    let mut properties = HashMap::<String, Variant>::new();
    properties.insert(
        "org.freedesktop.Secret.Item.Label".to_owned(),
        Variant::from_variant(&"Geng-Ultimate administrator password".to_variant()),
    );
    properties.insert(
        "org.freedesktop.Secret.Item.Attributes".to_owned(),
        Variant::from_variant(&secret_attributes().to_variant()),
    );
    let secret = (
        session,
        Vec::<u8>::new(),
        password.as_bytes().to_vec(),
        "text/plain",
    );
    let reply = call(
        bus,
        collection.as_str(),
        "org.freedesktop.Secret.Collection",
        "CreateItem",
        &(properties, secret, true).to_variant(),
    )?;
    let prompt: ObjectPath = reply
        .child_value(1)
        .get()
        .ok_or_else(|| "Secret Service returned an invalid save prompt".to_owned())?;
    if prompt.as_str() != "/" {
        complete_prompt(bus, &prompt)?;
    }
    Ok(())
}

fn unlock_items(bus: &gio::DBusConnection, items: &[ObjectPath]) -> Result<(), String> {
    let reply = call(
        bus,
        SERVICE_PATH,
        SERVICE_INTERFACE,
        "Unlock",
        &(items.to_vec()).to_variant(),
    )?;
    let prompt: ObjectPath = reply
        .child_value(1)
        .get()
        .ok_or_else(|| "Secret Service returned an invalid unlock prompt".to_owned())?;
    if prompt.as_str() != "/" {
        complete_prompt(bus, &prompt)?;
    }
    Ok(())
}

fn complete_prompt(bus: &gio::DBusConnection, prompt: &ObjectPath) -> Result<(), String> {
    let (sender, receiver) = mpsc::channel();
    let subscription = bus.subscribe_to_signal(
        Some(SERVICE),
        Some(PROMPT_INTERFACE),
        Some("Completed"),
        Some(prompt.as_str()),
        None,
        gio::DBusSignalFlags::NONE,
        move |signal| {
            let dismissed = signal
                .parameters
                .child_value(0)
                .get::<bool>()
                .unwrap_or(true);
            let _ = sender.send(dismissed);
        },
    );
    call(
        bus,
        prompt.as_str(),
        PROMPT_INTERFACE,
        "Prompt",
        &("",).to_variant(),
    )?;

    let context = glib::MainContext::default();
    let deadline = Instant::now() + Duration::from_secs(300);
    let result = loop {
        while context.pending() {
            context.iteration(false);
        }
        if let Ok(dismissed) = receiver.try_recv() {
            break if dismissed {
                Err("The desktop password collection remained locked".to_owned())
            } else {
                Ok(())
            };
        }
        if Instant::now() >= deadline {
            break Err("Timed out waiting for the desktop password collection".to_owned());
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    drop(subscription);
    result
}

fn open_session(bus: &gio::DBusConnection) -> Result<ObjectPath, String> {
    let plain_input = Variant::from_variant(&"".to_variant());
    let reply = call(
        bus,
        SERVICE_PATH,
        SERVICE_INTERFACE,
        "OpenSession",
        &("plain", plain_input).to_variant(),
    )?;
    reply
        .child_value(1)
        .get::<ObjectPath>()
        .ok_or_else(|| "Secret Service returned an invalid session".to_owned())
}

fn secret_attributes() -> HashMap<String, String> {
    HashMap::from([
        ("application".to_owned(), APP_ID.to_owned()),
        (
            "purpose".to_owned(),
            "linux-administrator-password".to_owned(),
        ),
        (
            "username".to_owned(),
            std::env::var("USER").unwrap_or_else(|_| "unknown".to_owned()),
        ),
    ])
}

fn call(
    bus: &gio::DBusConnection,
    path: &str,
    interface: &str,
    method: &str,
    parameters: &Variant,
) -> Result<Variant, String> {
    bus.call_sync(
        Some(SERVICE),
        path,
        interface,
        method,
        Some(parameters),
        None,
        gio::DBusCallFlags::NONE,
        30_000,
        None::<&gio::Cancellable>,
    )
    .map_err(|error| format!("Secure password storage failed: {error}"))
}

fn prompt_password(error: Option<&str>) -> Option<String> {
    let answer = std::rc::Rc::new(std::cell::RefCell::new(None::<String>));
    let error = error.map(str::to_owned);
    let application = gtk::Application::builder()
        .application_id(&format!(
            "io.github.gtzx26.GengUltimate.AdminAuth.P{}",
            std::process::id()
        ))
        .build();
    let answer_for_activate = answer.clone();
    application.connect_activate(move |application| {
        let window = gtk::ApplicationWindow::builder()
            .application(application)
            .title("Geng-Ultimate · สิทธิ์ผู้ดูแล")
            .default_width(440)
            .resizable(false)
            .build();
        window.set_modal(true);
        let content = gtk::Box::new(gtk::Orientation::Vertical, 14);
        content.set_margin_top(24);
        content.set_margin_bottom(24);
        content.set_margin_start(24);
        content.set_margin_end(24);
        window.set_child(Some(&content));

        let heading = gtk::Label::new(Some("ยืนยันสิทธิ์ผู้ดูแลระบบ"));
        heading.add_css_class("title-2");
        heading.set_halign(gtk::Align::Start);
        content.append(&heading);

        let explanation = gtk::Label::new(Some(
            "ใส่รหัสผ่าน Linux ของคุณครั้งเดียว แอพจะเก็บไว้ในคลังรหัสผ่านที่เข้ารหัสของเดสก์ท็อป และจะถามใหม่เมื่อรหัสที่บันทึกไว้ใช้ไม่ได้",
        ));
        explanation.set_wrap(true);
        explanation.set_xalign(0.0);
        content.append(&explanation);

        if let Some(error) = error.as_deref() {
            let error_label = gtk::Label::new(Some(error));
            error_label.set_wrap(true);
            error_label.set_xalign(0.0);
            error_label.add_css_class("error");
            content.append(&error_label);
        }

        let password = gtk::Entry::new();
        password.set_visibility(false);
        password.set_placeholder_text(Some("รหัสผ่าน Linux"));
        password.set_activates_default(true);
        content.append(&password);

        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 10);
        buttons.set_halign(gtk::Align::End);
        let cancel = gtk::Button::with_label("ยกเลิก");
        let confirm = gtk::Button::with_label("ยืนยันและดำเนินการ");
        confirm.add_css_class("suggested-action");
        buttons.append(&cancel);
        buttons.append(&confirm);
        content.append(&buttons);
        window.set_default_widget(Some(&confirm));

        let answer_for_confirm = answer_for_activate.clone();
        let password_for_confirm = password.clone();
        let window_for_confirm = window.clone();
        let app_for_confirm = application.clone();
        confirm.connect_clicked(move |_| {
            let entered = password_for_confirm.text().to_string();
            password_for_confirm.set_text("");
            *answer_for_confirm.borrow_mut() = Some(entered);
            window_for_confirm.close();
            app_for_confirm.quit();
        });
        let window_for_cancel = window.clone();
        let app_for_cancel = application.clone();
        cancel.connect_clicked(move |_| {
            window_for_cancel.close();
            app_for_cancel.quit();
        });
        window.present();
        password.grab_focus();
    });
    let _ = application.run();
    let answer = answer.borrow_mut().take();
    answer
}

fn show_store_warning(error: &str) {
    let application = gtk::Application::builder()
        .application_id(&format!(
            "io.github.gtzx26.GengUltimate.AdminAuthNotice.P{}",
            std::process::id()
        ))
        .build();
    let message = error.to_owned();
    application.connect_activate(move |application| {
        let window = gtk::ApplicationWindow::builder()
            .application(application)
            .title("Geng-Ultimate")
            .default_width(440)
            .resizable(false)
            .build();
        let content = gtk::Box::new(gtk::Orientation::Vertical, 14);
        content.set_margin_top(24);
        content.set_margin_bottom(24);
        content.set_margin_start(24);
        content.set_margin_end(24);
        window.set_child(Some(&content));
        let label = gtk::Label::new(Some(&format!(
            "รหัสผ่านถูกต้อง แต่บันทึกในคลังรหัสผ่านไม่สำเร็จ แอพจะดำเนินการครั้งนี้ต่อไป และอาจถามรหัสอีกครั้ง\n\n{message}"
        )));
        label.set_wrap(true);
        label.set_xalign(0.0);
        content.append(&label);
        let confirm = gtk::Button::with_label("ดำเนินการต่อ");
        confirm.add_css_class("suggested-action");
        confirm.set_halign(gtk::Align::End);
        content.append(&confirm);
        let window_for_confirm = window.clone();
        let app_for_confirm = application.clone();
        confirm.connect_clicked(move |_| {
            window_for_confirm.close();
            app_for_confirm.quit();
        });
        window.present();
    });
    let _ = application.run();
}

fn clear_password(password: &mut String) {
    // Clear the local copy before its allocation is released.
    unsafe { password.as_mut_vec().fill(0) };
    password.clear();
}

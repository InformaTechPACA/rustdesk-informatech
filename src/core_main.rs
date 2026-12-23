#[cfg(any(target_os = "windows", target_os = "macos"))]
use crate::client::translate;
#[cfg(not(debug_assertions))]
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use crate::platform::breakdown_callback;
use base::config::keys;
#[cfg(not(debug_assertions))]
#[cfg(not(any(target_os = "android", target_os = "ios")))]
use base::platform::register_breakdown_handler;
use hbb_common::{config, log};
#[cfg(windows)]
use tauri_winrt_notification::{Duration, Sound, Toast};

#[macro_export]
macro_rules! my_println{
    ($($arg:tt)*) => {
        #[cfg(not(windows))]
        println!("{}", format_args!($($arg)*));
        #[cfg(windows)]
        crate::platform::message_box(
            &format!("{}", format_args!($($arg)*))
        );
    };
}

/// shared by flutter and sciter main function
///
/// [Note]
/// If it returns [`None`], then the process will terminate, and flutter gui will not be started.
/// If it returns [`Some`], then the process will continue, and flutter gui will be started.
#[cfg(not(any(target_os = "android", target_os = "ios")))]
pub fn core_main() -> Option<Vec<String>> {
    if !crate::common::global_init() {
        return None;
    }
    crate::load_custom_client();
    // InformaTech (S-078, Scylla 17/11): the first thing done with the command line. A password on it in any form (an
    // old option, a link of ours naming one) and `--play` end the process here with exit code 2, before anything
    // reads, forwards or logs an argument: the Windows runner dispatches to a running window only after this function
    // returned (flutter/windows/runner/main.cpp), and `core_main_invoke_new_connection` runs further down.
    if let Some(refus) = crate::common::informatech_refus_au_demarrage(
        &crate::common::informatech_ligne_a_verifier(),
        &crate::get_uri_prefix(),
    ) {
        println!("{refus}");
        std::process::exit(2);
    }
    #[cfg(windows)]
    if !crate::platform::windows::bootstrap() {
        // return None to terminate the process
        return None;
    }
    let mut args = Vec::new();
    let mut flutter_args = Vec::new();
    let mut i = 0;
    let mut _is_elevate = false;
    let mut _is_run_as_system = false;
    let mut _is_quick_support = false;
    let mut _is_flutter_invoke_new_connection = false;
    let mut no_server = false;
    let mut arg_exe = Default::default();
    for arg in std::env::args() {
        if i == 0 {
            arg_exe = arg;
        } else if i > 0 {
            #[cfg(feature = "flutter")]
            if [
                "--connect",
                "--play",
                "--file-transfer",
                "--view-camera",
                "--port-forward",
                "--terminal",
                "--rdp",
            ]
            .contains(&arg.as_str())
            {
                _is_flutter_invoke_new_connection = true;
            }
            if arg == "--elevate" {
                _is_elevate = true;
            } else if arg == "--run-as-system" {
                _is_run_as_system = true;
            } else if arg == "--quick_support" {
                _is_quick_support = true;
            } else if arg == "--no-server" {
                no_server = true;
            } else {
                args.push(arg);
            }
        }
        i += 1;
    }
    #[cfg(any(target_os = "linux", target_os = "windows"))]
    if args.is_empty() {
        #[cfg(target_os = "linux")]
        let should_check_start_tray = crate::check_process("--server", false);
        // We can use `crate::check_process("--server", false)` on Windows.
        // Because `--server` process is the System user's process. We can't get the arguments in `check_process()`.
        // We can assume that self service running means the server is also running on Windows.
        #[cfg(target_os = "windows")]
        let should_check_start_tray = crate::platform::is_self_service_running()
            && crate::platform::is_cur_exe_the_installed();
        if should_check_start_tray && !crate::check_process("--tray", true) {
            #[cfg(target_os = "linux")]
            hbb_common::allow_err!(crate::platform::check_autostart_config());
            hbb_common::allow_err!(crate::run_me(vec!["--tray"]));
        }
    }
    #[cfg(not(debug_assertions))]
    #[cfg(not(any(target_os = "android", target_os = "ios")))]
    register_breakdown_handler(breakdown_callback);
    #[cfg(target_os = "linux")]
    #[cfg(feature = "flutter")]
    {
        let (k, v) = ("LIBGL_ALWAYS_SOFTWARE", "1");
        if config::option2bool(
            "allow-always-software-render",
            &config::Config::get_option("allow-always-software-render"),
        ) {
            std::env::set_var(k, v);
        } else {
            std::env::remove_var(k);
        }
    }
    #[cfg(windows)]
    if args.contains(&"--connect".to_string()) || args.contains(&"--view-camera".to_string()) {
        base::platform::windows::start_cpu_performance_monitor();
    }
    #[cfg(feature = "flutter")]
    if _is_flutter_invoke_new_connection {
        return core_main_invoke_new_connection(std::env::args());
    }
    let click_setup = cfg!(windows) && args.is_empty() && crate::common::is_setup(&arg_exe);
    if click_setup && !config::is_disable_installation() {
        args.push("--install".to_owned());
        flutter_args.push("--install".to_string());
    }
    if args.contains(&"--noinstall".to_string()) {
        args.clear();
    }
    // The portable wrapper injects `--install` when its name ends with `install.exe`,
    // including `no-install.exe`. Drop the argument instead of exiting so disabled
    // clients can continue running as portable applications.
    if config::is_disable_installation() {
        args.retain(|arg| arg != "--install");
        flutter_args.retain(|arg| arg != "--install");
    }
    if args.len() > 0 {
        if args[0] == "--version" {
            println!("{}", crate::VERSION);
            return None;
        } else if args[0] == "--build-date" {
            println!("{}", crate::BUILD_DATE);
            return None;
        }
    }
    #[cfg(windows)]
    {
        _is_quick_support |= !crate::platform::is_installed()
            && args.is_empty()
            && (is_quick_support_exe(&arg_exe)
                || config::LocalConfig::get_option("pre-elevate-service") == "Y"
                || (!click_setup && crate::platform::is_elevated(None).unwrap_or(false)));
        crate::portable_service::client::set_quick_support(_is_quick_support);
    }
    let mut log_name = "".to_owned();
    // Keep portable-service logs under a stable directory name.
    let has_portable_service_shmem_arg = args
        .iter()
        .any(|arg| arg.starts_with("--portable-service-shmem-name="));
    if has_portable_service_shmem_arg {
        log_name = "portable-service".to_owned();
    } else if args.len() > 0 && args[0].starts_with("--") {
        let name = args[0].replace("--", "");
        if !name.is_empty() {
            log_name = name;
        }
    }
    hbb_common::init_log(false, &log_name);

    // linux uni (url) go here.
    #[cfg(all(target_os = "linux", feature = "flutter"))]
    if args.len() > 0 && args[0].starts_with(&crate::get_uri_prefix()) {
        return try_send_by_dbus(args[0].clone());
    }

    #[cfg(windows)]
    if !crate::platform::is_installed()
        && args.is_empty()
        && _is_quick_support
        && !_is_elevate
        && !_is_run_as_system
    {
        use crate::portable_service::client;
        if let Err(e) = client::start_portable_service(client::StartPara::Direct) {
            log::error!("Failed to start portable service: {:?}", e);
        }
    }
    #[cfg(windows)]
    if !crate::platform::is_installed() && (_is_elevate || _is_run_as_system) {
        crate::platform::elevate_or_run_as_system(click_setup, _is_elevate, _is_run_as_system);
        return None;
    }
    if args.is_empty() || crate::common::is_empty_uni_link(&args[0]) {
        #[cfg(target_os = "macos")]
        {
            crate::platform::macos::try_remove_temp_update_dir(None);
        }

        #[cfg(windows)]
        {
            crate::platform::try_remove_temp_update_files();
            hbb_common::config::PeerConfig::preload_peers();
        }
        std::thread::spawn(move || crate::start_server(false, no_server));
    } else {
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        // Root CLI management commands must talk to the user `--server` main IPC.
        // Example: `sudo rustdesk --option custom-rendezvous-server` should query the
        // user's IPC instead of root's `/tmp/<app>-0/ipc`; `connect()` still limits this
        // routing to empty-postfix main IPC only.
        let _user_main_ipc_scope = if crate::platform::is_installed()
            && is_root()
            && is_user_main_ipc_scope_cli_command(&args)
        {
            Some(crate::ipc::UserMainIpcScope::new())
        } else {
            None
        };

        #[cfg(windows)]
        {
            use crate::platform;
            if args[0] == "--uninstall" {
                // S-163: only the kit's replacement keeps the addresses; anything else after it is ignored, as before.
                let garder = args.get(1).map(|a| a.as_str()) == Some(platform::INFORMATECH_GARDER_ADRESSES);
                if let Err(err) = platform::uninstall_me(true, garder) {
                    log::error!("Failed to uninstall: {}", err);
                }
                return None;
            } else if args[0] == "--update" {
                if config::is_disable_installation() {
                    return None;
                }

                let text = match crate::platform::prepare_custom_client_update() {
                    Err(e) => {
                        log::error!("Error preparing custom client update: {}", e);
                        "Update failed!".to_string()
                    }
                    Ok(false) => "Update failed!".to_string(),
                    Ok(true) => match platform::update_me(false) {
                        Ok(_) => "Updated successfully!".to_string(),
                        Err(err) => {
                            log::error!("Failed with error: {err}");
                            "Update failed!".to_string()
                        }
                    },
                };
                Toast::new(Toast::POWERSHELL_APP_ID)
                    .title(&config::APP_NAME.read().unwrap())
                    .text1(&translate(text))
                    .sound(Some(Sound::Default))
                    .duration(Duration::Short)
                    .show()
                    .ok();
                return None;
            } else if args[0] == "--after-install" {
                if let Err(err) = platform::run_after_install() {
                    log::error!("Failed to after-install: {}", err);
                }
                return None;
            } else if args[0] == "--before-uninstall" {
                if let Err(err) = platform::run_before_uninstall() {
                    log::error!("Failed to before-uninstall: {}", err);
                }
                return None;
            } else if args[0] == "--silent-install" {
                if config::is_disable_installation() {
                    return None;
                }
                let (printer_override, debug) = parse_silent_install_args(&args);
                let options = platform::get_silent_install_options(printer_override);
                let res = platform::install_me(options, "".to_owned(), true, debug);
                let text = match res {
                    Ok(_) => translate("Installation Successful!".to_string()),
                    Err(err) => {
                        println!("Failed with error: {err}");
                        translate("Installation failed!".to_string())
                    }
                };
                Toast::new(Toast::POWERSHELL_APP_ID)
                    .title(&config::APP_NAME.read().unwrap())
                    .text1(&text)
                    .sound(Some(Sound::Default))
                    .duration(Duration::Short)
                    .show()
                    .ok();
                return None;
            } else if args[0] == platform::INFORMATECH_FIN_JOURNAL {
                crate::informatech_journal::fin_a_la_desinstallation();
                return None;
            } else if args[0] == "--uninstall-cert" {
                #[cfg(windows)]
                hbb_common::allow_err!(crate::platform::windows::uninstall_cert());
                return None;
            } else if args[0] == "--install-idd" {
                #[cfg(windows)]
                if crate::virtual_display_manager::is_virtual_display_supported() {
                    hbb_common::allow_err!(
                        crate::virtual_display_manager::rustdesk_idd::install_update_driver()
                    );
                }
                return None;
            } else if args[0] == "--portable-service" {
                crate::platform::elevate_or_run_as_system(
                    click_setup,
                    _is_elevate,
                    _is_run_as_system,
                );
                return None;
            } else if args[0] == "--uninstall-amyuni-idd" {
                #[cfg(windows)]
                hbb_common::allow_err!(
                    crate::virtual_display_manager::amyuni_idd::uninstall_driver()
                );
                return None;
            } else if args[0] == "--install-remote-printer" {
                #[cfg(windows)]
                if crate::platform::is_win_10_or_greater() {
                    match remote_printer::install_update_printer(&crate::get_app_name()) {
                        Ok(_) => {
                            log::info!("Remote printer installed/updated successfully");
                        }
                        Err(e) => {
                            log::error!("Failed to install/update the remote printer: {}", e);
                        }
                    }
                } else {
                    log::error!("Win10 or greater required!");
                }
                return None;
            } else if args[0] == "--uninstall-remote-printer" {
                #[cfg(windows)]
                if crate::platform::is_win_10_or_greater() {
                    remote_printer::uninstall_printer(&crate::get_app_name());
                    log::info!("Remote printer uninstalled");
                }
                return None;
            }
        }
        #[cfg(target_os = "macos")]
        {
            use crate::platform;
            if args[0] == "--update" {
                if args.len() > 1 && args[1].ends_with(".dmg") {
                    // Version check is unnecessary unless downgrading to an older version
                    // that lacks "update dmg" support. This is a special case since we cannot
                    // detect the version before extracting the DMG, so we skip the check.
                    let dmg_path = &args[1];
                    println!("Updating from DMG: {}", dmg_path);
                    match platform::update_from_dmg(dmg_path) {
                        Ok(_) => {
                            println!("Update process from DMG started successfully.");
                            // The new process will handle the rest. We can exit.
                        }
                        Err(err) => {
                            eprintln!("Failed to start update from DMG: {}", err);
                        }
                    }
                } else {
                    println!("Starting update process...");
                    log::info!("Starting update process...");
                    let _text = match platform::update_me() {
                        Ok(_) => {
                            println!("{}", translate("Updated successfully!".to_string()));
                            log::info!("Updated successfully!");
                        }
                        Err(err) => {
                            eprintln!("Update failed with error: {}", err);
                            log::error!("Update failed with error: {err}");
                        }
                    };
                }
                return None;
            }
        }
        if args[0] == "--remove" {
            if args.len() == 2 {
                // sleep a while so that process of removed exe exit
                std::thread::sleep(std::time::Duration::from_secs(1));
                std::fs::remove_file(&args[1]).ok();
                return None;
            }
        } else if args[0] == "--tray" {
            if !crate::check_process("--tray", true) {
                crate::tray::start_tray();
            }
            return None;
        } else if args[0] == "--install-service" {
            log::info!("start --install-service");
            crate::platform::install_service();
            return None;
        } else if args[0] == "--uninstall-service" {
            log::info!("start --uninstall-service");
            crate::platform::uninstall_service(false, true);
            return None;
        } else if args[0] == "--service" {
            log::info!("start --service");
            crate::start_os_service();
            return None;
        } else if args[0] == "--server" {
            log::info!("start --server with user {}", crate::username());
            #[cfg(target_os = "linux")]
            {
                hbb_common::allow_err!(crate::platform::check_autostart_config());
                std::process::Command::new("pkill")
                    .arg("-f")
                    .arg(&format!("{} --tray", crate::get_app_name().to_lowercase()))
                    .status()
                    .ok();
                hbb_common::allow_err!(crate::run_me(vec!["--tray"]));
            }
            #[cfg(windows)]
            crate::privacy_mode::restore_reg_connectivity(true, false);
            #[cfg(any(target_os = "linux", target_os = "windows"))]
            {
                crate::start_server(true, false);
            }
            #[cfg(target_os = "macos")]
            {
                let handler = std::thread::spawn(move || crate::start_server(true, false));
                crate::tray::start_tray();
                // prevent server exit when encountering errors from tray
                hbb_common::allow_err!(handler.join());
            }
            return None;
        } else if args[0] == "--import-config" {
            if args.len() == 2 {
                let filepath;
                let path = std::path::Path::new(&args[1]);
                if !path.is_absolute() {
                    let mut cur = std::env::current_dir().unwrap();
                    cur.push(path);
                    filepath = cur.to_str().unwrap().to_string();
                } else {
                    filepath = path.to_str().unwrap().to_string();
                }
                import_config(&filepath);
            }
            return None;
        } else if args[0] == "--password" || args[0] == "--password-stdin" || args[0] == "--password-random" {
            // InformaTech (S-078): exit code 0 means « the service took the password » and nothing else: the Hub's
            // elevated callers can read nothing but the exit code. These two refusals used to end with 0.
            if is_cli_setting_change_disabled() {
                println!("Settings are disabled!");
                std::process::exit(1);
            }
            if config::Config::is_disable_change_permanent_password() {
                println!("Changing permanent password is disabled!");
                std::process::exit(1);
            }
            // InformaTech (S-078): the password comes from stdin (`--password-stdin`) or is drawn here
            // (`--password-random`); `--password <value>` is refused. A refusal exits with a non-zero code and never
            // prints « Done! », so a caller that was missed fails loudly.
            let secret = match crate::common::informatech_secret_de_commande(
                &args,
                crate::common::informatech_lire_secret_stdin,
            ) {
                Ok(secret) => secret,
                Err(refus) => {
                    println!("{refus}");
                    std::process::exit(2);
                }
            };
            if crate::platform::is_installed() && is_root() {
                if let Err(err) = crate::ipc::set_permanent_password(secret) {
                    println!("{err}");
                    std::process::exit(1);
                } else {
                    println!("Done!");
                }
            } else {
                println!("Installation and administrative privileges required!");
                std::process::exit(1);
            }
            return None;
        } else if args[0] == "--set-unlock-pin" {
            if config::Config::is_disable_unlock_pin() {
                println!("Unlock PIN is disabled!");
                return None;
            }
            #[cfg(feature = "flutter")]
            if args.len() == 2 {
                if crate::platform::is_installed() && is_root() {
                    if let Err(err) = crate::ipc::set_unlock_pin(args[1].to_owned(), false) {
                        println!("{err}");
                    } else {
                        println!("Done!");
                    }
                } else {
                    println!("Installation and administrative privileges required!");
                }
            }
            return None;
        } else if args[0] == "--get-id" {
            println!("{}", crate::ipc::get_id());
            return None;
        } else if args[0] == "--informatech-rotation" {
            // InformaTech (A12): configuration read from stdin (never from the command line), elevated only.
            #[cfg(windows)]
            {
                // Scylla 17/11: 0 only when the state was written (or cleared); 1 not installed or not elevated,
                // 2 input refused, 3 cannot write (see informatech_rotation::commande).
                if crate::platform::is_installed() && is_root() {
                    match crate::informatech_rotation::commande(&args[1..]) {
                        Ok(()) => println!("Done!"),
                        Err((code, err)) => {
                            println!("{err}");
                            std::process::exit(code);
                        }
                    }
                } else {
                    println!("Installation and administrative privileges required!");
                    std::process::exit(1);
                }
            }
            return None;
        } else if args[0] == "--close-connections" {
            // InformaTech: end every incoming session on this computer (hub « Terminer la session »).
            // Same rule: 0 only when the order reached the service.
            match crate::common::informatech_close_connections() {
                Ok(()) => println!("Done!"),
                Err(err) => {
                    println!("{err}");
                    std::process::exit(1);
                }
            }
            return None;
        } else if args[0] == "--set-id" {
            if is_cli_setting_change_disabled() {
                println!("Settings are disabled!");
                return None;
            }
            if config::Config::is_disable_change_id() {
                println!("Changing ID is disabled!");
                return None;
            }
            if args.len() == 2 {
                if crate::platform::is_installed() && is_root() {
                    let old_id = crate::ipc::get_id();
                    let mut res = crate::ui_interface::change_id_shared(args[1].to_owned(), old_id);
                    if res.is_empty() {
                        res = "Done!".to_owned();
                    }
                    println!("{}", res);
                } else {
                    println!("Installation and administrative privileges required!");
                }
            }
            return None;
        } else if args[0] == "--config" {
            if args.len() == 2 && !args[0].contains("host=") {
                if crate::platform::is_installed() && is_root() {
                    // encrypted string used in renaming exe.
                    let name = if args[1].ends_with(".exe") {
                        args[1].to_owned()
                    } else {
                        format!("{}.exe", args[1])
                    };
                    if let Ok(lic) = crate::custom_server::get_custom_server_from_string(&name) {
                        if !lic.host.is_empty() {
                            crate::ui_interface::set_option("key".into(), lic.key);
                            crate::ui_interface::set_option(
                                "custom-rendezvous-server".into(),
                                lic.host,
                            );
                            crate::ui_interface::set_option("api-server".into(), lic.api);
                            crate::ui_interface::set_option("relay-server".into(), lic.relay);
                        }
                    }
                } else {
                    println!("Installation and administrative privileges required!");
                }
            }
            return None;
        } else if args[0] == "--option" {
            // InformaTech (S-097): every refusal below exits non-zero, so a script or the Hub sees it.
            if is_cli_setting_change_disabled() {
                println!("Settings are disabled!");
                std::process::exit(1);
            }
            if crate::platform::is_installed() && is_root() {
                if args.len() == 2 {
                    let options = crate::ipc::get_options();
                    println!("{}", options.get(&args[1]).unwrap_or(&"".to_owned()));
                } else if args.len() == 3 {
                    if crate::common::informatech_option_verrouillee(&args[1]) {
                        println!("This option is locked in this build.");
                        std::process::exit(1);
                    }
                    crate::ipc::set_option(&args[1], &args[2]);
                }
            } else {
                println!("Installation and administrative privileges required!");
                std::process::exit(1);
            }
            return None;
        } else if args[0] == "--assign" {
            if config::Config::no_register_device() {
                println!("Cannot assign an unregistrable device!");
            } else if crate::platform::is_installed() && is_root() {
                let max = args.len() - 1;
                let pos = args.iter().position(|x| x == "--token").unwrap_or(max);
                if pos < max {
                    let token = args[pos + 1].to_owned();
                    let id = crate::ipc::get_id();
                    let uuid = crate::encode64(hbb_common::get_uuid());
                    let get_value = |c: &str| {
                        let pos = args.iter().position(|x| x == c).unwrap_or(max);
                        if pos < max {
                            Some(args[pos + 1].to_owned())
                        } else {
                            None
                        }
                    };
                    let user_name = get_value("--user_name");
                    let strategy_name = get_value("--strategy_name");
                    let address_book_name = get_value("--address_book_name");
                    let address_book_tag = get_value("--address_book_tag");
                    let address_book_alias = get_value("--address_book_alias");
                    let address_book_password = get_value("--address_book_password");
                    let address_book_note = get_value("--address_book_note");
                    let device_group_name = get_value("--device_group_name");
                    let note = get_value("--note");
                    let device_username = get_value("--device_username");
                    let device_name = get_value("--device_name");
                    let mut body = serde_json::json!({
                        "id": id,
                        "uuid": uuid,
                    });
                    let header = "Authorization: Bearer ".to_owned() + &token;
                    if user_name.is_none()
                        && strategy_name.is_none()
                        && address_book_name.is_none()
                        && device_group_name.is_none()
                        && note.is_none()
                        && device_username.is_none()
                        && device_name.is_none()
                    {
                        println!(
                            r#"At least one of the following options is required:
  --user_name
  --strategy_name
  --address_book_name
  --device_group_name
  --note
  --device_username
  --device_name"#
                        );
                    } else {
                        if let Some(name) = user_name {
                            body["user_name"] = serde_json::json!(name);
                        }
                        if let Some(name) = strategy_name {
                            body["strategy_name"] = serde_json::json!(name);
                        }
                        if let Some(name) = address_book_name {
                            body["address_book_name"] = serde_json::json!(name);
                            if let Some(name) = address_book_tag {
                                body["address_book_tag"] = serde_json::json!(name);
                            }
                            if let Some(name) = address_book_alias {
                                body["address_book_alias"] = serde_json::json!(name);
                            }
                            if let Some(name) = address_book_password {
                                body["address_book_password"] = serde_json::json!(name);
                            }
                            if let Some(name) = address_book_note {
                                body["address_book_note"] = serde_json::json!(name);
                            }
                        }
                        if let Some(name) = device_group_name {
                            body["device_group_name"] = serde_json::json!(name);
                        }
                        if let Some(name) = note {
                            body["note"] = serde_json::json!(name);
                        }
                        if let Some(name) = device_username {
                            body["device_username"] = serde_json::json!(name);
                        }
                        if let Some(name) = device_name {
                            body["device_name"] = serde_json::json!(name);
                        }
                        let url = crate::ui_interface::get_api_server() + "/api/devices/cli";
                        match crate::post_request_sync(url, body.to_string(), &header) {
                            Err(err) => println!("{}", err),
                            Ok(text) => {
                                if text.is_empty() {
                                    println!("Done!");
                                } else {
                                    println!("{}", text);
                                }
                            }
                        }
                    }
                } else {
                    println!("--token is required!");
                }
            } else {
                println!("Installation and administrative privileges required!");
            }
            return None;
        } else if args[0] == "--deploy" {
            if config::Config::no_register_device() {
                println!("Cannot deploy an unregistrable device!");
            } else if config::is_outgoing_only() {
                println!("Cannot deploy Outgoing-only clients.");
            } else if crate::platform::is_installed() && is_root() {
                let max = args.len() - 1;
                let pos = args.iter().position(|x| x == "--token").unwrap_or(max);
                if pos >= max {
                    println!("--token is required!");
                    return None;
                }
                let token = args[pos + 1].to_owned();
                let get_value = |c: &str| {
                    let pos = args.iter().position(|x| x == c).unwrap_or(max);
                    if pos < max {
                        Some(args[pos + 1].to_owned())
                    } else {
                        None
                    }
                };
                // An empty --id (e.g. an unset var) would deploy a blank id; the Android flow guards this too (#15146).
                let new_id = get_value("--id").filter(|s| !s.is_empty());
                match crate::ui_interface::deploy_device(token, new_id) {
                    crate::ui_interface::DeployResult::Ok => {
                        println!("Device deployed.");
                    }
                    crate::ui_interface::DeployResult::NotEnabled => {
                        println!("Server does not require deployment.");
                        std::process::exit(3);
                    }
                    crate::ui_interface::DeployResult::InvalidInput => {
                        println!("Invalid input.");
                        std::process::exit(5);
                    }
                    crate::ui_interface::DeployResult::IdTaken(id) => {
                        println!(
                            "Id `{}` is already used by another machine on the server.",
                            id
                        );
                        std::process::exit(6);
                    }
                    crate::ui_interface::DeployResult::Error(err) => {
                        println!("{}", err);
                        std::process::exit(1);
                    }
                }
            } else {
                println!("Installation and administrative privileges required!");
            }
            return None;
        } else if args[0] == "--check-hwcodec-config" {
            #[cfg(feature = "hwcodec")]
            crate::ipc::hwcodec_process();
            return None;
        } else if args[0] == "--terminal-helper" {
            // Terminal helper process - runs as user to create ConPTY
            // This is needed because ConPTY has compatibility issues with CreateProcessAsUserW
            #[cfg(target_os = "windows")]
            {
                let helper_args: Vec<String> = args[1..].to_vec();
                if let Err(e) = crate::server::terminal_helper::run_terminal_helper(&helper_args) {
                    log::error!("Terminal helper failed: {}", e);
                }
            }
            return None;
        } else if args[0] == "--cm" {
            // call connection manager to establish connections
            // meanwhile, return true to call flutter window to show control panel
            crate::ui_interface::start_option_status_sync();
        } else if args[0] == "--whiteboard" {
            #[cfg(not(any(target_os = "android", target_os = "ios")))]
            {
                crate::whiteboard::run();
            }
            return None;
        } else if args[0] == "-gtk-sudo" {
            // rustdesk service kill `rustdesk --` processes
            #[cfg(target_os = "linux")]
            if args.len() > 2 {
                crate::platform::gtk_sudo::exec();
            }
            return None;
        }
    }
    //_async_logger_holder.map(|x| x.flush());
    #[cfg(feature = "flutter")]
    return Some(flutter_args);
    #[cfg(not(feature = "flutter"))]
    return Some(args);
}

fn import_config(path: &str) {
    use hbb_common::{config::*, get_exe_time, get_modified_time};
    let path2 = path.replace(".toml", "2.toml");
    let path2 = std::path::Path::new(&path2);
    let path = std::path::Path::new(path);
    log::info!("import config from {:?} and {:?}", path, path2);
    let config: Config = load_path(path.into());
    if config.is_empty() {
        log::info!("Empty source config, skipped");
        return;
    }
    if get_modified_time(&path) > get_modified_time(&Config::file())
        && get_modified_time(&path) < get_exe_time()
    {
        if store_path(Config::file(), config).is_err() {
            log::info!("config written");
        }
    }
    let config2: Config2 = load_path(path2.into());
    if get_modified_time(&path2) > get_modified_time(&Config2::file()) {
        if store_path(Config2::file(), config2).is_err() {
            log::info!("config2 written");
        }
    }
}

/// invoke a new connection
///
/// [Note]
/// this is for invoke new connection from dbus.
/// If it returns [`None`], then the process will terminate, and flutter gui will not be started.
/// If it returns [`Some`], then the process will continue, and flutter gui will be started.
#[cfg(feature = "flutter")]
fn core_main_invoke_new_connection(mut args: std::env::Args) -> Option<Vec<String>> {
    let mut authority = None;
    let mut id = None;
    let mut param_array = vec![];
    // InformaTech (S-078): the password read from stdin, kept apart from what the arguments give.
    let mut secret: Option<String> = None;
    let mut presse_papiers_client = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--connect" | "--play" | "--file-transfer" | "--view-camera" | "--port-forward"
            | "--terminal" | "--rdp" => {
                authority = Some((&arg.to_string()[2..]).to_owned());
                id = args.next();
            }
            // InformaTech (S-078): `--connect <id> --password-stdin` reads the password from stdin; a password on the
            // command line is refused.
            "--password-stdin" => match crate::common::informatech_lire_secret_stdin() {
                Ok(password) => {
                    // For a window that already runs (sent over the in-process link below), and for this process's
                    // own Flutter side when it is the first window (taken once through the bridge).
                    crate::common::informatech_deposer_secret_connexion(password.clone());
                    secret = Some(password);
                }
                Err(refus) => {
                    println!("{refus}");
                    std::process::exit(2);
                }
            },
            "--password" => {
                println!("{}", crate::common::INFORMATECH_REFUS_MOT_DE_PASSE_ARGV);
                std::process::exit(2);
            }
            "--relay" => {
                param_array.push(format!("relay=true"));
            }
            crate::common::INFORMATECH_ARG_PRESSE_PAPIERS_CLIENT => {
                crate::common::informatech_deposer_presse_papiers_client();
                presse_papiers_client = true;
            }
            // inner
            "--switch_uuid" => {
                if let Some(switch_uuid) = args.next() {
                    param_array.push(format!("switch_uuid={switch_uuid}"));
                }
            }
            _ => {}
        }
    }
    let mut uni_links = Default::default();
    if let Some(authority) = authority {
        if let Some(mut id) = id {
            let app_name = crate::get_app_name();
            let ext = format!(".{}", app_name.to_lowercase());
            if id.ends_with(&ext) {
                id = id.replace(&ext, "");
            }
            // InformaTech (S-078, Scylla 17/11): the password of this link comes from stdin only; an id or a
            // parameter given as an argument that names one is refused.
            uni_links = match crate::common::informatech_lien_de_connexion(
                &crate::get_uri_prefix(),
                &authority,
                &id,
                &param_array,
                secret.as_deref(),
            ) {
                Ok(lien) => lien,
                Err(refus) => {
                    println!("{refus}");
                    std::process::exit(2);
                }
            };
        }
    }
    if uni_links.is_empty() {
        return None;
    }

    #[cfg(target_os = "linux")]
    return try_send_by_dbus(uni_links);

    #[cfg(windows)]
    {
        use winapi::um::winuser::WM_USER;
        // InformaTech (S-078, Scylla 17/11): the link may carry the password read from stdin: it goes only to a
        // window of this very executable. A window of that name owned by anything else gets nothing, and this
        // process ends (no window of its own either: the caller sees the refusal).
        return match crate::platform::informatech_envoyer_a_notre_fenetre(
            &crate::platform::FLUTTER_RUNNER_WIN32_WINDOW_CLASS,
            &crate::get_app_name(),
            (WM_USER + 2) as _, // referred from unilinks desktop pub
            uni_links.as_str(),
        ) {
            crate::platform::InformatechEnvoi::Envoye => {
                if presse_papiers_client {
                    println!("{}", crate::common::INFORMATECH_PRESSE_PAPIERS_IGNORE);
                    std::process::exit(3);
                }
                None
            }
            crate::platform::InformatechEnvoi::PasDeFenetre => Some(Vec::new()),
            crate::platform::InformatechEnvoi::Etrangere => {
                log::warn!("informatech: a window of our name belongs to another program, the link was not sent");
                println!("{}", crate::common::INFORMATECH_REFUS_FENETRE_ETRANGERE);
                std::process::exit(2);
            }
        };
    }
    #[cfg(target_os = "macos")]
    {
        return if let Err(_) = crate::ipc::send_url_scheme(uni_links) {
            Some(Vec::new())
        } else {
            None
        };
    }
}

#[cfg(all(target_os = "linux", feature = "flutter"))]
fn try_send_by_dbus(uni_links: String) -> Option<Vec<String>> {
    use crate::dbus::invoke_new_connection;

    match invoke_new_connection(uni_links) {
        Ok(()) => {
            return None;
        }
        Err(err) => {
            log::error!("{}", err.as_ref());
            // return Some to invoke this url by self
            return Some(Vec::new());
        }
    }
}

#[cfg(not(any(target_os = "android", target_os = "ios")))]
fn is_root() -> bool {
    #[cfg(windows)]
    {
        return crate::platform::is_elevated(None).unwrap_or_default()
            || crate::platform::is_root();
    }
    #[allow(unreachable_code)]
    crate::platform::is_root()
}

#[cfg(any(target_os = "linux", target_os = "macos", test))]
fn is_user_main_ipc_scope_cli_command(args: &[String]) -> bool {
    matches!(
        args.first().map(String::as_str),
        Some("--password")
            | Some("--password-stdin")
            | Some("--password-random")
            | Some("--set-unlock-pin")
            | Some("--get-id")
            | Some("--set-id")
            | Some("--config")
            | Some("--option")
            | Some("--assign")
            | Some("--deploy")
    )
}

#[inline]
fn is_cli_setting_change_disabled() -> bool {
    let option = keys::OPTION_ALLOW_COMMAND_LINE_SETTINGS_WHEN_SETTINGS_DISABLED;
    let allow_command_line_settings =
        config::option2bool(option, &crate::get_builtin_option(option));
    config::is_disable_settings() && !allow_command_line_settings
}

#[cfg(windows)]
fn parse_silent_install_args(args: &[String]) -> (Option<bool>, bool) {
    let mut printer_override = None;
    let mut debug = false;

    for arg in args.iter().skip(1) {
        match arg.as_str() {
            "printer=1" => printer_override = Some(true),
            "printer=0" => printer_override = Some(false),
            "debug" => debug = true,
            _ => {}
        }
    }

    (printer_override, debug)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(values: &[&str]) -> Vec<String> {
        values.iter().map(|value| value.to_string()).collect()
    }

    /// S-078 (Scylla 17/11, condition c): a second « <exe> <link with password> » exits 2 before anything is forwarded.
    /// The decision itself is `common::informatech_refus_au_demarrage` (tested there); this pins WHERE it is taken:
    /// first in `core_main`, before any other read of the command line, and before the two places that hand a command
    /// line to a window that already runs (`core_main_invoke_new_connection` here, the uni-links dispatch of the
    /// Windows runner, which calls the engine first). The same on a real process is owed on the Windows build.
    /// S-097 (Scylla 23/11): inside `--option`, the three refusals exit 1 (the decision on a locked key is
    /// `common::informatech_option_verrouillee`, tested there), and a locked key is refused before it is stored.
    #[test]
    fn informatech_s097_refused_option_exits_non_zero() {
        let moteur = include_str!("core_main.rs");
        let debut = moteur.find("} else if args[0] == \"--option\" {").expect("--option branch");
        let fin = debut + moteur[debut..].find("} else if args[0] == \"--assign\" {").expect("next branch");
        let branche = &moteur[debut..fin];
        for refus in ["Settings are disabled!", "This option is locked in this build.", "Installation and administrative privileges required!"] {
            let i = branche.find(refus).unwrap_or_else(|| panic!("{refus}"));
            let suite = &branche[i..];
            let sortie = suite.find("std::process::exit(1);").unwrap_or_else(|| panic!("no exit after {refus}"));
            assert!(suite[..sortie].matches('\n').count() <= 1, "exit right after: {refus}");
        }
        let verrou = branche.find("crate::common::informatech_option_verrouillee(&args[1])").expect("lock check");
        assert!(verrou < branche.find("crate::ipc::set_option(&args[1], &args[2]);").expect("set_option"));
    }

    #[test]
    fn informatech_s078_refusal_comes_before_any_forwarding() {
        let place = |source: &str, quoi: &str| source.find(quoi).unwrap_or_else(|| panic!("not found: {quoi}"));
        let moteur = include_str!("core_main.rs");
        let entree = place(moteur, "pub fn core_main() -> Option<Vec<String>> {");
        let refus = place(moteur, "if let Some(refus) = crate::common::informatech_refus_au_demarrage(");
        let sortie = place(moteur, "std::process::exit(2);");
        assert!(entree < refus && refus < sortie);
        // The refusal reads the command line itself (Rust's argv and, on Windows, the raw line); nothing in this
        // file reads it before the exit.
        let lecture = place(moteur, "crate::common::informatech_ligne_a_verifier()");
        assert!(refus < lecture && lecture < sortie);
        assert!(sortie < place(moteur, "std::env::args()"));
        for apres in [
            "crate::platform::windows::bootstrap()",
            "for arg in std::env::args() {",
            "return core_main_invoke_new_connection(std::env::args());",
            "crate::platform::informatech_envoyer_a_notre_fenetre(",
            "crate::ipc::send_url_scheme(uni_links)",
            "try_send_by_dbus(uni_links)",
        ] {
            assert!(sortie < place(moteur, apres), "{apres}");
        }
        let lanceur = include_str!("../flutter/windows/runner/main.cpp");
        let appel = place(lanceur, "rustdesk_core_main(&args_len)");
        assert!(appel < place(lanceur, "::FindWindowW("));
        assert!(appel < place(lanceur, "DispatchToUniLinksDesktop(hwnd);"));
    }

    /// S-078 (Scylla 17/11): the viewer never prints what may hold the password: a session window's launch arguments
    /// (their JSON carries it), a window message's arguments, a link. debugPrint reaches stdout in release builds.
    /// Reads every Dart file of flutter/lib: each `print(` / `debugPrint(` call, to its closing parenthesis, must not
    /// name one of those. A name outside this list (an alias of the arguments) is beyond this check.
    #[test]
    fn informatech_s078_viewer_never_prints_its_arguments() {
        const INTERDITS: &[&str] = &[
            "call.arguments", "$args", "${args", "$arguments", "${arguments", "kBootArgs", "$cmdArgs", "${cmdArgs", "$uri",
            "${uri", "$link", "${link", "$initialLink", "${initialLink", "$url", "${url",
            // Scylla 18/11: the secret itself, our link, a JSON dump, a concatenation.
            "$password", "${password", "$secret", "${secret", "$lien", "${lien", "jsonEncode(", "+ args", "args +",
            "+ password", "password +", "+ url", "url +", "+ uri", "uri +", "+ link", "link +",
        ];
        // Scylla 18/11: every way Dart writes a line out, by the name right before the opening parenthesis (spaces
        // allowed: « print ( »): print, debugPrint, debugPrintStack, debugPrintSynchronously, debugPrintThrottled,
        // log / developer.log, stdout.write(ln), stderr.write(ln).
        fn ecrit(nom: &str) -> bool {
            ["print", "Print", "PrintStack", "PrintSynchronously", "PrintThrottled", ".log", "stdout.write", "stderr.write", "stdout.writeln", "stderr.writeln"]
                .iter()
                .any(|f| nom.ends_with(f))
                || nom == "log"
        }
        fn fichiers(d: &std::path::Path, sortie: &mut Vec<std::path::PathBuf>) {
            for e in std::fs::read_dir(d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    fichiers(&p, sortie);
                } else if p.extension().is_some_and(|x| x == "dart") {
                    sortie.push(p);
                }
            }
        }
        let mut dart = Vec::new();
        fichiers(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("flutter").join("lib"), &mut dart);
        assert!(dart.len() > 100, "flutter/lib not found or nearly empty");
        let mut fautes = Vec::new();
        for p in &dart {
            // The generated bridge has no print of ours, and is not always generated where the tests run.
            if p.to_string_lossy().contains("generated_bridge") {
                continue;
            }
            let s = std::fs::read_to_string(p).unwrap_or_default();
            let mut i = 0;
            // Argos P3, Scylla 18/11: each « ( » whose name before it (dots kept, spaces skipped) writes a line out.
            let prochain = |d: usize| -> Option<(usize, usize)> {
                let mut k = d;
                while let Some(o) = s[k..].find('(') {
                    let ouvre = k + o;
                    let avant = s[..ouvre].trim_end();
                    let nom_debut = avant.char_indices().rev().find(|(_, c)| !(c.is_ascii_alphanumeric() || *c == '_' || *c == '.')).map_or(0, |(x, c)| x + c.len_utf8());
                    if ecrit(&avant[nom_debut..]) {
                        return Some((nom_debut, ouvre + 1));
                    }
                    k = ouvre + 1;
                }
                None
            };
            while let Some((debut, apres)) = prochain(i) {
                let mut j = apres;
                let mut profondeur = 1;
                for (n, c) in s[j..].char_indices() {
                    profondeur += match c {
                        '(' => 1,
                        ')' => -1,
                        _ => 0,
                    };
                    if profondeur == 0 {
                        j += n + 1;
                        break;
                    }
                }
                let appel = &s[debut..j.max(apres).min(s.len())];
                if let Some(t) = INTERDITS.iter().find(|t| appel.contains(*t)) {
                    fautes.push(format!("{}:{} names {t}", p.display(), s[..debut].lines().count()));
                }
                i = j.max(apres);
            }
        }
        assert!(fautes.is_empty(), "the viewer prints what may hold the password:\n{}", fautes.join("\n"));
    }

    #[test]
    fn user_main_ipc_scope_cli_command_matches_management_commands_only() {
        for command in [
            "--password",
            "--password-stdin",
            "--password-random",
            "--set-unlock-pin",
            "--get-id",
            "--set-id",
            "--config",
            "--option",
            "--assign",
            "--deploy",
        ] {
            assert!(is_user_main_ipc_scope_cli_command(&args(&[command])));
        }

        for command in [
            "--service",
            "--server",
            "--tray",
            "--cm",
            "--check-hwcodec-config",
            "--connect",
        ] {
            assert!(!is_user_main_ipc_scope_cli_command(&args(&[command])));
        }
    }
}

/// Check if the executable is a Quick Support version.
/// Note: This function must be kept in sync with `libs/portable/src/main.rs`.
#[cfg(windows)]
#[inline]
fn is_quick_support_exe(exe: &str) -> bool {
    let exe = exe.to_lowercase();
    exe.contains("-qs-") || exe.contains("-qs.exe") || exe.contains("_qs.exe")
}

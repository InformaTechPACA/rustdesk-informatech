use crate::client::translate;
#[cfg(windows)]
use crate::ipc::Data;
#[cfg(windows)]
use hbb_common::tokio;
use hbb_common::{allow_err, log};
use base::config::keys;
use std::sync::{Arc, Mutex};
#[cfg(windows)]
use std::time::Duration;

/// InformaTech C1 (P4, c1-visible SPEC §3): the tray's « Arrêter l'accès permanent » opens this window in its own
/// process (flutter/lib/desktop/pages/informatech_arret.dart, `kInformatechArgArret`), with one more argument while a
/// connection is open (`kInformatechArgEnConnexion`).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) const INFORMATECH_ARG_ARRET: &str = "--informatech-arret";
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) const INFORMATECH_ARG_EN_CONNEXION: &str = "--informatech-en-connexion";
/// Styx's words (Leia/revues/20261220-c1-textes-client.md §1), the typographic apostrophe of Gon's boards.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) const INFORMATECH_ARRETER: &str = "Arrêter l’accès permanent";

/// P4, SPEC §3: the other entries of the menu, Styx's words (no-break space before « ? », Gon §5).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) const INFORMATECH_QUI: &str = "Qui est connecté\u{a0}?";
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) const INFORMATECH_TERMINER: &str = "Terminer la session";
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) const INFORMATECH_A_PROPOS: &str = "À propos et licence";
/// P4, SPEC §1: the « Personne n'est connecté » and « À propos et licence » windows, each in its own process
/// (informatech_arret.dart).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) const INFORMATECH_ARG_PERSONNE: &str = "--informatech-personne";
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) const INFORMATECH_ARG_A_PROPOS: &str = "--informatech-a-propos";
/// P4, SPEC §2-3: the connected window's (`--cm`) title, so the tray can bring it to the front. Never shown: the
/// window has no title bar of its own.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) const INFORMATECH_TITRE_CONNECTE: &str = "InformaTech Assistance · connexion";

#[cfg_attr(not(windows), allow(dead_code))]
/// P4, SPEC §3: the tooltip's second line for a permanent access at rest.
pub(crate) fn informatech_ligne_permanent(date: &str) -> String {
    format!("Accès permanent jusqu’au {date}")
}

/// P4, SPEC §3: the tooltip's second line. `connectes`: authorized connections; `douteuse`: one of them came in by a
/// click on the NOT verified window (then never « InformaTech », Styx); `permanent`: the date while a standing
/// agreement would let a login in without a click. Connected wins over the permanent date (Gon's table).
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn informatech_infobulle(connectes: usize, douteuse: bool, permanent: Option<&str>) -> String {
    match (connectes, douteuse, permanent) {
        (0, _, Some(date)) => informatech_ligne_permanent(date),
        (0, _, None) => "Personne n’est connecté".to_owned(),
        (_, true, _) => "Quelqu’un est connecté".to_owned(),
        (_, false, _) => "InformaTech est connecté".to_owned(),
    }
}

/// P4, SPEC §3: one entry of the tray's menu.
#[cfg_attr(not(windows), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InformatechEntree {
    Qui,
    Terminer,
    Arreter,
    Separateur,
    APropos,
}

/// P4, SPEC §3, Gon's table: Qui est connecté ? · (Terminer la session while connected) · (Arrêter l'accès
/// permanent while one stands) · — · À propos et licence. A connection not verified has the same menu.
#[cfg_attr(not(windows), allow(dead_code))]
pub(crate) fn informatech_menu(connecte: bool, permanent: bool) -> Vec<InformatechEntree> {
    use InformatechEntree::*;
    let mut v = vec![Qui];
    if connecte {
        v.push(Terminer);
    }
    if permanent {
        v.push(Arreter);
    }
    v.extend([Separateur, APropos]);
    v
}

#[cfg_attr(not(windows), allow(dead_code))]
/// P4: the stop window's arguments.
pub(crate) fn informatech_args_arret(sessions: usize) -> Vec<&'static str> {
    let mut args = vec![INFORMATECH_ARG_ARRET];
    if sessions > 0 {
        args.push(INFORMATECH_ARG_EN_CONNEXION);
    }
    args
}

pub fn start_tray() {
    if crate::ui_interface::get_builtin_option(keys::OPTION_HIDE_TRAY) == "Y" {
        #[cfg(not(target_os = "macos"))]
        {
            return;
        }
    }

    #[cfg(target_os = "linux")]
    crate::server::check_zombie();

    allow_err!(make_tray());
}

fn make_tray() -> hbb_common::ResultType<()> {
    // https://github.com/tauri-apps/tray-icon/blob/dev/examples/tao.rs
    use hbb_common::anyhow::Context;
    use tao::event_loop::{ControlFlow, EventLoopBuilder};
    use tray_icon::{
        menu::{Menu, MenuEvent, MenuItem},
        TrayIcon, TrayIconBuilder, TrayIconEvent as TrayEvent,
    };

    // Duplicated tray icons kept piling up through the blind spots of
    // `check_process("--tray", ..)`. https://github.com/rustdesk/rustdesk/issues/15689
    #[cfg(windows)]
    if !crate::platform::windows::try_lock_tray_single_instance() {
        log::info!("Another tray process is already running in this session, exit");
        return Ok(());
    }

    let icon;
    #[cfg(target_os = "macos")]
    {
        icon = include_bytes!("../res/mac-tray-dark-x2.png"); // use as template, so color is not important
    }
    #[cfg(not(target_os = "macos"))]
    {
        icon = include_bytes!("../res/tray-icon.ico");
    }

    let (icon_rgba, icon_width, icon_height) = {
        let image = load_icon_from_asset()
            .unwrap_or(image::load_from_memory(icon).context("Failed to open icon path")?)
            .into_rgba8();
        let (width, height) = image.dimensions();
        let rgba = image.into_raw();
        (rgba, width, height)
    };
    let icon = tray_icon::Icon::from_rgba(icon_rgba, icon_width, icon_height)
        .context("Failed to open icon")?;

    let mut event_loop = EventLoopBuilder::new().build();

    let tray_menu = Menu::new();
    let hide_stop_service = crate::ui_interface::get_builtin_option(
        keys::OPTION_HIDE_STOP_SERVICE,
    ) == "Y";
    // The tray icon is only shown when the service is running, so we don't need to check
    // the `stop-service` option here.
    let quit_i = if !hide_stop_service {
        Some(MenuItem::new(translate("Stop service".to_owned()), true, None))
    } else {
        None
    };
    let open_i = MenuItem::new(translate("Open".to_owned()), true, None);
    // InformaTech C1 (P4, SPEC §3): on Windows the menu is Gon's, rebuilt on each change of state (`InformatechMenu`);
    // upstream's « Open » and « Stop service » are not in it.
    #[cfg(not(windows))]
    if let Some(quit_i) = &quit_i {
        tray_menu.append_items(&[&open_i, quit_i]).ok();
    } else {
        tray_menu.append_items(&[&open_i]).ok();
    }
    #[cfg(windows)]
    let mut informatech_menu_i = InformatechMenu::new();
    #[cfg(windows)]
    informatech_menu_i.appliquer(&tray_menu, false, false);
    // `informatech_permanent`: the date while the service says a standing agreement would let a login in without a
    // click (`Data::InformatechPermanent`). `informatech_sessions`: every connection, a request included (the stop
    // window's extra line). `informatech_connectes`: authorized ones, and whether one is not verified.
    #[cfg(windows)]
    let mut informatech_permanent: Option<String> = None;
    #[cfg(windows)]
    let mut informatech_sessions: usize = 0;
    #[cfg(windows)]
    let mut informatech_connectes: (usize, bool) = (0, false);
    #[cfg(windows)]
    let mut fenetre_arret: Option<std::process::Child> = None;
    #[cfg(windows)]
    let mut fenetre_personne: Option<std::process::Child> = None;
    #[cfg(windows)]
    let mut fenetre_a_propos: Option<std::process::Child> = None;
    let tooltip = |connectes: usize, douteuse: bool, permanent: Option<&str>| {
        if cfg!(windows) {
            format!("{}\n{}", crate::get_app_name(), informatech_infobulle(connectes, douteuse, permanent))
        } else {
            format!("{} {}", crate::get_app_name(), translate("Service is running".to_owned()))
        }
    };
    let mut _tray_icon: Arc<Mutex<Option<TrayIcon>>> = Default::default();

    let menu_channel = MenuEvent::receiver();
    let tray_channel = TrayEvent::receiver();
    #[cfg(windows)]
    let (ipc_sender, ipc_receiver) = std::sync::mpsc::channel::<Data>();

    let open_func = move || {
        if cfg!(not(feature = "flutter")) {
            crate::run_me::<&str>(vec![]).ok();
            return;
        }
        #[cfg(target_os = "macos")]
        crate::platform::macos::handle_application_should_open_untitled_file();
        #[cfg(target_os = "windows")]
        {
            // Do not use "start uni link" way, it may not work on some Windows, and pop out error
            // dialog, I found on one user's desktop, but no idea why, Windows is shit.
            // Use `run_me` instead.
            // `allow_multiple_instances` in `flutter/windows/runner/main.cpp` allows only one instance without args.
            crate::run_me::<&str>(vec![]).ok();
        }
        #[cfg(target_os = "linux")]
        {
            // Do not use "xdg-open", it won't read the config.
            if crate::dbus::invoke_new_connection(crate::get_uri_prefix()).is_err() {
                if let Ok(task) = crate::run_me::<&str>(vec![]) {
                    crate::server::CHILD_PROCESS.lock().unwrap().push(task);
                }
            }
        }
    };

    #[cfg(windows)]
    std::thread::spawn(move || {
        start_query_session_count(ipc_sender.clone());
    });
    #[cfg(windows)]
    let mut last_click = std::time::Instant::now();
    #[cfg(target_os = "macos")]
    {
        use tao::platform::macos::EventLoopExtMacOS;
        event_loop.set_activation_policy(tao::platform::macos::ActivationPolicy::Accessory);
    }
    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::WaitUntil(
            std::time::Instant::now() + std::time::Duration::from_millis(100),
        );

        if let tao::event::Event::NewEvents(tao::event::StartCause::Init) = event {
            // for fixing https://github.com/rustdesk/rustdesk/discussions/10210#discussioncomment-14600745
            // so we start tray, but not to show it
            if crate::ui_interface::get_builtin_option(keys::OPTION_HIDE_TRAY) == "Y" {
                return;
            }
            // We create the icon once the event loop is actually running
            // to prevent issues like https://github.com/tauri-apps/tray-icon/issues/90
            let mut builder = TrayIconBuilder::new()
                .with_id(crate::get_app_name().to_lowercase())
                .with_menu(Box::new(tray_menu.clone()))
                .with_tooltip(tooltip(0, false, None))
                .with_icon(icon.clone());
            #[cfg(target_os = "macos")]
            {
                builder = builder.with_icon_as_template(true);
            }
            #[cfg(target_os = "windows")]
            {
                // Required since tray-icon 0.17
                // Fixes #15215, #15222, #15410
                builder = builder.with_menu_on_left_click(false);
            }
            let tray = builder.build();
            match tray {
                Ok(tray) => _tray_icon = Arc::new(Mutex::new(Some(tray))),
                Err(err) => {
                    log::error!("Failed to create tray icon: {}", err);
                }
            };

            // We have to request a redraw here to have the icon actually show up.
            // Tao only exposes a redraw method on the Window so we use core-foundation directly.
            #[cfg(target_os = "macos")]
            unsafe {
                use core_foundation::runloop::{CFRunLoopGetMain, CFRunLoopWakeUp};

                let rl = CFRunLoopGetMain();
                CFRunLoopWakeUp(rl);
            }
        }

        if let Ok(event) = menu_channel.try_recv() {
            // P4: one window of each kind at a time; a second click while it is open does nothing.
            #[cfg(windows)]
            if [&informatech_menu_i.qui, &informatech_menu_i.terminer, &informatech_menu_i.arret, &informatech_menu_i.a_propos]
                .iter()
                .any(|i| event.id == i.id())
            {
                let m = &informatech_menu_i;
                if event.id == m.arret.id() {
                    informatech_ouvrir(&mut fenetre_arret, informatech_args_arret(informatech_sessions));
                } else if event.id == m.qui.id() {
                    informatech_qui(informatech_connectes.0 > 0, informatech_permanent.as_deref(), &mut fenetre_personne);
                } else if event.id == m.terminer.id() {
                    // Off the event loop: the main IPC may take a second to answer.
                    std::thread::spawn(|| {
                        if let Err(e) = crate::common::informatech_close_connections() {
                            log::warn!("informatech: « Terminer la session » from the tray not delivered: {e}");
                        }
                    });
                } else if event.id == m.a_propos.id() {
                    informatech_ouvrir(&mut fenetre_a_propos, vec![INFORMATECH_ARG_A_PROPOS]);
                }
                return;
            }
            if let Some(quit_i) = &quit_i {
                if event.id == quit_i.id() {
                    /* failed in windows, seems no permission to check system process
                    if !crate::check_process("--server", false) {
                        *control_flow = ControlFlow::Exit;
                        return;
                    }
                    */
                    // Remove the icon first: on success `uninstall_service()` ends
                    // this process with `std::process::exit`, which skips the
                    // destructor that would remove it, leaving a ghost icon behind.
                    #[cfg(windows)]
                    let _ = _tray_icon
                        .lock()
                        .unwrap()
                        .as_mut()
                        .map(|t| t.set_visible(false));
                    if !crate::platform::uninstall_service(false, false) {
                        *control_flow = ControlFlow::Exit;
                    }
                    // Still alive, so stopping the service failed or was cancelled
                    // in the UAC prompt. Show the icon again.
                    #[cfg(windows)]
                    let _ = _tray_icon
                        .lock()
                        .unwrap()
                        .as_mut()
                        .map(|t| t.set_visible(true));
                } else if event.id == open_i.id() {
                    open_func();
                }
            } else if event.id == open_i.id() {
                open_func();
            }
        }

        if let Ok(_event) = tray_channel.try_recv() {
            #[cfg(target_os = "windows")]
            match _event {
                TrayEvent::Click {
                    button,
                    button_state,
                    ..
                } => {
                    if button == tray_icon::MouseButton::Left
                        && button_state == tray_icon::MouseButtonState::Up
                    {
                        if last_click.elapsed() < std::time::Duration::from_secs(1) {
                            return;
                        }
                        // P4, SPEC §3: a left click does what « Qui est connecté ? » does.
                        informatech_qui(informatech_connectes.0 > 0, informatech_permanent.as_deref(), &mut fenetre_personne);
                        last_click = std::time::Instant::now();
                    }
                }
                _ => {}
            }
        }

        #[cfg(windows)]
        if let Ok(data) = ipc_receiver.try_recv() {
            match data {
                Data::ControlledSessionCount(count) => {
                    informatech_sessions = count;
                }
                Data::InformatechPermanent(Some(date)) => {
                    informatech_permanent = date;
                }
                Data::InformatechConnectes(Some(c)) => {
                    informatech_connectes = c;
                }
                _ => {}
            }
            // P4, SPEC §3: menu and tooltip follow every change (only changes are passed on).
            informatech_menu_i.appliquer(&tray_menu, informatech_connectes.0 > 0, informatech_permanent.is_some());
            let (n, douteuse) = informatech_connectes;
            _tray_icon
                .lock()
                .unwrap()
                .as_mut()
                .map(|t| t.set_tooltip(Some(tooltip(n, douteuse, informatech_permanent.as_deref()))));
        }
    });
}

/// P4, SPEC §3: the tray's own entries, put back in Gon's order on each change of state.
#[cfg(windows)]
struct InformatechMenu {
    qui: tray_icon::menu::MenuItem,
    terminer: tray_icon::menu::MenuItem,
    arret: tray_icon::menu::MenuItem,
    separateur: tray_icon::menu::PredefinedMenuItem,
    a_propos: tray_icon::menu::MenuItem,
    etat: Option<(bool, bool)>,
}

#[cfg(windows)]
impl InformatechMenu {
    fn new() -> Self {
        use tray_icon::menu::{MenuItem, PredefinedMenuItem};
        Self {
            qui: MenuItem::new(INFORMATECH_QUI, true, None),
            terminer: MenuItem::new(INFORMATECH_TERMINER, true, None),
            arret: MenuItem::new(INFORMATECH_ARRETER, true, None),
            separateur: PredefinedMenuItem::separator(),
            a_propos: MenuItem::new(INFORMATECH_A_PROPOS, true, None),
            etat: None,
        }
    }

    /// Every entry out, then those of `informatech_menu` in its order. Nothing done if the state did not change.
    fn appliquer(&mut self, menu: &tray_icon::menu::Menu, connecte: bool, permanent: bool) {
        use tray_icon::menu::IsMenuItem;
        if self.etat == Some((connecte, permanent)) {
            return;
        }
        self.etat = Some((connecte, permanent));
        let tous: [&dyn IsMenuItem; 5] = [&self.qui, &self.terminer, &self.arret, &self.separateur, &self.a_propos];
        for item in tous {
            menu.remove(item).ok();
        }
        for entree in informatech_menu(connecte, permanent) {
            let item: &dyn IsMenuItem = match entree {
                InformatechEntree::Qui => &self.qui,
                InformatechEntree::Terminer => &self.terminer,
                InformatechEntree::Arreter => &self.arret,
                InformatechEntree::Separateur => &self.separateur,
                InformatechEntree::APropos => &self.a_propos,
            };
            menu.append(item).ok();
        }
    }
}

/// P4: opens one of our windows in its own process, unless the last one opened is still there.
#[cfg(windows)]
fn informatech_ouvrir(fenetre: &mut Option<std::process::Child>, args: Vec<&str>) {
    let ouverte = fenetre.as_mut().is_some_and(|f| matches!(f.try_wait(), Ok(None)));
    if !ouverte {
        *fenetre = crate::run_me(args).ok();
    }
}

/// P4, SPEC §3: « Qui est connecté ? » and a left click. Connected: the connected window to the front, full size (it
/// grows back when it takes the focus). Otherwise: « Personne n'est connecté ». Connected but no such window: nothing
/// shown, never « Personne » (the line would be false).
#[cfg(windows)]
fn informatech_qui(connecte: bool, permanent: Option<&str>, fenetre_personne: &mut Option<std::process::Child>) {
    if connecte {
        if !crate::platform::windows::informatech_premier_plan(INFORMATECH_TITRE_CONNECTE) {
            log::warn!("informatech: connected, but the connected window was not found");
        }
        return;
    }
    // Board 6: with a standing agreement, its date under « Personne n'est connecté ».
    let mut args = vec![INFORMATECH_ARG_PERSONNE];
    args.extend(permanent);
    informatech_ouvrir(fenetre_personne, args);
}

#[cfg(windows)]
#[tokio::main(flavor = "current_thread")]
async fn start_query_session_count(sender: std::sync::mpsc::Sender<Data>) {
    let mut last_count = 0;
    // InformaTech C1 (P4): asked every 5 s; only a change is passed on.
    let mut dernier_permanent: Option<Option<String>> = None;
    let mut derniers_connectes: Option<(usize, bool)> = None;
    let mut tour: u32 = 0;
    loop {
        if let Ok(mut c) = crate::ipc::connect(1000, "").await {
            let mut timer = crate::rustdesk_interval(tokio::time::interval(Duration::from_secs(1)));
            loop {
                tokio::select! {
                    res = c.next() => {
                        match res {
                            Err(err) => {
                                log::error!("ipc connection closed: {}", err);
                                break;
                            }

                            Ok(Some(Data::ControlledSessionCount(count))) => {
                                if count != last_count {
                                    last_count = count;
                                    sender.send(Data::ControlledSessionCount(count)).ok();
                                }
                            }
                            Ok(Some(Data::InformatechPermanent(Some(date)))) => {
                                if dernier_permanent.as_ref() != Some(&date) {
                                    dernier_permanent = Some(date.clone());
                                    sender.send(Data::InformatechPermanent(Some(date))).ok();
                                }
                            }
                            Ok(Some(Data::InformatechConnectes(Some(c)))) => {
                                if derniers_connectes != Some(c) {
                                    derniers_connectes = Some(c);
                                    sender.send(Data::InformatechConnectes(Some(c))).ok();
                                }
                            }
                            _ => {}
                        }
                    }

                    _ = timer.tick() => {
                        c.send(&Data::ControlledSessionCount(0)).await.ok();
                        // P4, SPEC §3: asked every second like the count, so the tooltip follows a click at once.
                        c.send(&Data::InformatechConnectes(None)).await.ok();
                        if tour % 5 == 0 {
                            c.send(&Data::InformatechPermanent(None)).await.ok();
                        }
                        tour = tour.wrapping_add(1);
                    }
                }
            }
        }
        hbb_common::sleep(1.).await;
    }
}

fn load_icon_from_asset() -> Option<image::DynamicImage> {
    let Some(path) = std::env::current_exe().map_or(None, |x| x.parent().map(|x| x.to_path_buf()))
    else {
        return None;
    };
    #[cfg(target_os = "macos")]
    let path = path.join("../Frameworks/App.framework/Resources/flutter_assets/assets/icon.png");
    #[cfg(windows)]
    let path = path.join(r"data\flutter_assets\assets\icon.png");
    #[cfg(target_os = "linux")]
    let path = path.join(r"data/flutter_assets/assets/icon.png");
    if path.exists() {
        if let Ok(image) = image::open(path) {
            return Some(image);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// P4: the tray and the window agree on their arguments; the stop window gets the « connection open » line only
    /// while one is; Styx's words.
    #[test]
    fn informatech_p4_the_tray_opens_the_stop_window() {
        assert_eq!(informatech_args_arret(0), vec![INFORMATECH_ARG_ARRET]);
        assert_eq!(informatech_args_arret(2), vec![INFORMATECH_ARG_ARRET, INFORMATECH_ARG_EN_CONNEXION]);
        let fenetre = include_str!("../flutter/lib/desktop/pages/informatech_arret.dart").replace("\r\n", "\n");
        assert!(fenetre.contains(&format!("const String kInformatechArgArret = '{INFORMATECH_ARG_ARRET}';")));
        assert!(fenetre.contains(&format!("const String kInformatechArgEnConnexion = '{INFORMATECH_ARG_EN_CONNEXION}';")));
        assert_eq!(INFORMATECH_ARRETER, "Arrêter l’accès permanent");
        assert_eq!(informatech_ligne_permanent("31/01/2027"), "Accès permanent jusqu’au 31/01/2027");
    }

    /// P4, SPEC §3: Gon's table of tooltips and menus, row by row.
    #[test]
    fn informatech_p4_the_tray_follows_gons_table() {
        use InformatechEntree::*;
        // At rest.
        assert_eq!(informatech_infobulle(0, false, None), "Personne n’est connecté");
        assert_eq!(informatech_menu(false, false), vec![Qui, Separateur, APropos]);
        // Connected (verified).
        assert_eq!(informatech_infobulle(1, false, None), "InformaTech est connecté");
        assert_eq!(informatech_menu(true, false), vec![Qui, Terminer, Separateur, APropos]);
        // Permanent, at rest.
        assert_eq!(informatech_infobulle(0, false, Some("31/01/2027")), "Accès permanent jusqu’au 31/01/2027");
        assert_eq!(informatech_menu(false, true), vec![Qui, Arreter, Separateur, APropos]);
        // Permanent and connected: the connection wins in the tooltip.
        assert_eq!(informatech_infobulle(2, false, Some("31/01/2027")), "InformaTech est connecté");
        assert_eq!(informatech_menu(true, true), vec![Qui, Terminer, Arreter, Separateur, APropos]);
        // A connection not verified: never « InformaTech », whatever else stands.
        assert_eq!(informatech_infobulle(1, true, None), "Quelqu’un est connecté");
        assert_eq!(informatech_infobulle(2, true, Some("31/01/2027")), "Quelqu’un est connecté");
        // Nobody connected: a stale « not verified » flag says nothing.
        assert_eq!(informatech_infobulle(0, true, None), "Personne n’est connecté");
        assert_eq!(INFORMATECH_QUI, "Qui est connecté\u{a0}?");
        assert_eq!(INFORMATECH_TERMINER, "Terminer la session");
        assert_eq!(INFORMATECH_A_PROPOS, "À propos et licence");
        // The windows' arguments and the connected window's title are the same strings on the Flutter side, and the
        // runner lets each start its own process.
        let fenetre = include_str!("../flutter/lib/desktop/pages/informatech_arret.dart").replace("\r\n", "\n");
        assert!(fenetre.contains(&format!("const String kInformatechArgPersonne = '{INFORMATECH_ARG_PERSONNE}';")));
        assert!(fenetre.contains(&format!("const String kInformatechArgAPropos = '{INFORMATECH_ARG_A_PROPOS}';")));
        assert!(fenetre.contains(&format!("const String kInformatechTitreConnecte = '{INFORMATECH_TITRE_CONNECTE}';")));
        // P4, SPEC §2: the pill asks the date the tooltip shows by this key, and reads it in the tooltip's shape.
        let pilule = include_str!("../flutter/lib/desktop/pages/informatech_pilule.dart").replace("\r\n", "\n");
        assert!(pilule.contains("bind.mainGetCommon(key: 'informatech-permanent')"));
        assert!(include_str!("flutter_ffi.rs").contains("key == \"informatech-permanent\""));
        assert!(pilule.contains("_Textes.permanent(_permanent!)"));
        let ligne = informatech_ligne_permanent("$date");
        assert!(fenetre.contains(&format!("static String permanent(String date) => '{ligne}';")));
        let lanceur = include_str!("../flutter/windows/runner/main.cpp");
        for arg in [INFORMATECH_ARG_ARRET, INFORMATECH_ARG_PERSONNE, INFORMATECH_ARG_A_PROPOS] {
            assert!(lanceur.contains(&format!("\"{arg}\"")), "{arg} not in the runner's white list");
        }
    }
}

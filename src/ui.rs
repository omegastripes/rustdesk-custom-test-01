use std::{
    collections::HashMap,
    iter::FromIterator,
    sync::{Arc, Mutex},
};

use sciter::Value;

use hbb_common::{
    allow_err,
    config::{LocalConfig, PeerConfig},
    log,
};

#[cfg(not(feature = "flutter"))]
use crate::ui_session_interface::Session;
use crate::{common::get_app_name, ipc, ui_interface::*};

mod cm;
#[cfg(feature = "inline")]
pub mod inline;
pub mod remote;

#[allow(dead_code)]
type Status = (i32, bool, i64, String);

lazy_static::lazy_static! {
    // stupid workaround for https://sciter.com/forums/topic/crash-on-latest-tis-mac-sdk-sometimes/
    static ref STUPID_VALUES: Mutex<Vec<Arc<Vec<Value>>>> = Default::default();
}

#[cfg(not(feature = "flutter"))]
lazy_static::lazy_static! {
    pub static ref CUR_SESSION: Arc<Mutex<Option<Session<remote::SciterHandler>>>> = Default::default();
}

struct UIHostHandler;

pub fn start(args: &mut [String]) {
    #[cfg(target_os = "macos")]
    crate::platform::delegate::show_dock();
    #[cfg(all(target_os = "linux", feature = "inline"))]
    {
        let app_name = get_app_name().to_lowercase();
        let app_dir = std::env::var("APPDIR").unwrap_or("".to_string());
        let mut so_path = format!("/usr/share/{app_name}/libsciter-gtk.so");
        for (prefix, dir) in [
            ("", "/usr"),
            ("", "/app"),
            (&app_dir, "/usr"),
            (&app_dir, "/app"),
        ]
        .iter()
        {
            let path = format!("{prefix}{dir}/share/{app_name}/libsciter-gtk.so");
            if std::path::Path::new(&path).exists() {
                so_path = path;
                break;
            }
        }
        sciter::set_library(&so_path).ok();
    }
    #[cfg(windows)]
    // Check if there is a sciter.dll nearby.
    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            let sciter_dll_path = parent.join("sciter.dll");
            if sciter_dll_path.exists() {
                // Try to set the sciter dll.
                let p = sciter_dll_path.to_string_lossy().to_string();
                log::debug!("Found dll:{}, \n {:?}", p, sciter::set_library(&p));
            }
        }
    }
    // https://github.com/c-smile/sciter-sdk/blob/master/include/sciter-x-types.h
    // https://github.com/rustdesk/rustdesk/issues/132#issuecomment-886069737
    #[cfg(windows)]
    allow_err!(sciter::set_options(sciter::RuntimeOptions::GfxLayer(
        sciter::GFX_LAYER::WARP
    )));
    use sciter::SCRIPT_RUNTIME_FEATURES::*;
    allow_err!(sciter::set_options(sciter::RuntimeOptions::ScriptFeatures(
        ALLOW_FILE_IO as u8 | ALLOW_SOCKET_IO as u8 | ALLOW_EVAL as u8 | ALLOW_SYSINFO as u8
    )));
    let mut frame = sciter::WindowBuilder::main_window().create();
    #[cfg(windows)]
    allow_err!(sciter::set_options(sciter::RuntimeOptions::UxTheming(true)));
    frame.set_title(&crate::get_app_name());
    #[cfg(target_os = "macos")]
    crate::platform::delegate::make_menubar(frame.get_host(), args.is_empty());
    #[cfg(windows)]
    crate::platform::try_set_window_foreground(frame.get_hwnd() as _);
    let page;
    if args.len() > 1 && args[0] == "--play" {
        args[0] = "--connect".to_owned();
        let path: std::path::PathBuf = (&args[1]).into();
        let id = path
            .file_stem()
            .map(|p| p.to_str().unwrap_or(""))
            .unwrap_or("")
            .to_owned();
        args[1] = id;
    }
    if args.is_empty() {
        std::thread::spawn(move || check_zombie());
        crate::common::check_software_update();
        frame.event_handler(UI {});
        frame.sciter_handler(UIHostHandler {});
        page = "index.html";
        // Start pulse audio local server.
        #[cfg(target_os = "linux")]
        std::thread::spawn(crate::ipc::start_pa);
    } else if args[0] == "--install" {
        frame.event_handler(UI {});
        frame.sciter_handler(UIHostHandler {});
        page = "install.html";
    } else if args[0] == "--cm" {
        frame.register_behavior("connection-manager", move || {
            Box::new(cm::SciterConnectionManager::new())
        });
        page = "cm.html";
        *cm::HIDE_CM.lock().unwrap() = crate::ipc::get_config("hide_cm")
            .ok()
            .flatten()
            .unwrap_or_default()
            == "true";
    } else if (args[0] == "--connect"
        || args[0] == "--file-transfer"
        || args[0] == "--port-forward"
        || args[0] == "--rdp")
        && args.len() > 1
    {
        #[cfg(windows)]
        {
            let hw = frame.get_host().get_hwnd();
            crate::platform::windows::enable_lowlevel_keyboard(hw as _);
        }
        let mut iter = args.iter();
        let Some(cmd) = iter.next() else {
            log::error!("Failed to get cmd arg");
            return;
        };
        let cmd = cmd.to_owned();
        let Some(id) = iter.next() else {
            log::error!("Failed to get id arg");
            return;
        };
        let id = id.to_owned();
        let pass = iter.next().unwrap_or(&"".to_owned()).clone();
        let args: Vec<String> = iter.map(|x| x.clone()).collect();
        frame.set_title(&id);
        frame.register_behavior("native-remote", move || {
            let handler =
                remote::SciterSession::new(cmd.clone(), id.clone(), pass.clone(), args.clone());
            #[cfg(not(feature = "flutter"))]
            {
                *CUR_SESSION.lock().unwrap() = Some(handler.inner());
            }
            Box::new(handler)
        });
        page = "remote.html";
    } else {
        log::error!("Wrong command: {:?}", args);
        return;
    }
    #[cfg(feature = "inline")]
    {
        let html = if page == "index.html" {
            inline::get_index()
        } else if page == "cm.html" {
            inline::get_cm()
        } else if page == "install.html" {
            inline::get_install()
        } else {
            inline::get_remote()
        };
        frame.load_html(html.as_bytes(), Some(page));
    }
    #[cfg(not(feature = "inline"))]
    frame.load_file(&format!(
        "file://{}/src/ui/{}",
        std::env::current_dir()
            .map(|c| c.display().to_string())
            .unwrap_or("".to_owned()),
        page
    ));
    let hide_cm = *cm::HIDE_CM.lock().unwrap();
    if !args.is_empty() && args[0] == "--cm" && hide_cm {
        // run_app calls expand(show) + run_loop, we use collapse(hide) + run_loop instead to create a hidden window
        frame.collapse(true);
        frame.run_loop();
        return;
    }
    frame.run_app();
}

struct UI {}

impl UI {
    fn recent_sessions_updated(&self) -> bool {
        recent_sessions_updated()
    }

    fn get_id(&self) -> String {
        ipc::get_id()
    }

    fn temporary_password(&mut self) -> String {
        temporary_password()
    }

    fn update_temporary_password(&self) {
        update_temporary_password()
    }

    fn set_permanent_password(&self, password: String) {
        let _ = set_permanent_password_with_result(password);
    }

    fn is_local_permanent_password_set(&self) -> bool {
        is_local_permanent_password_set()
    }

    fn is_permanent_password_set(&self) -> bool {
        is_permanent_password_set()
    }

    fn get_remote_id(&mut self) -> String {
        LocalConfig::get_remote_id()
    }

    fn set_remote_id(&mut self, id: String) {
        LocalConfig::set_remote_id(&id);
    }

    fn goto_install(&mut self) {
        goto_install();
    }

    fn install_me(&mut self, _options: String, _path: String) {
        install_me(_options, _path, false, false);
    }

    fn update_me(&self, _path: String) {
        update_me(_path);
    }

    fn run_without_install(&self) {
        run_without_install();
    }

    fn show_run_without_install(&self) -> bool {
        show_run_without_install()
    }

    fn get_license(&self) -> String {
        get_license()
    }

    fn get_option(&self, key: String) -> String {
        get_option(key)
    }

    fn get_local_option(&self, key: String) -> String {
        get_local_option(key)
    }

    fn set_local_option(&self, key: String, value: String) {
        set_local_option(key, value);
    }

    fn peer_has_password(&self, id: String) -> bool {
        peer_has_password(id)
    }

    fn forget_password(&self, id: String) {
        forget_password(id)
    }

    fn get_peer_option(&self, id: String, name: String) -> String {
        get_peer_option(id, name)
    }

    fn set_peer_option(&self, id: String, name: String, value: String) {
        set_peer_option(id, name, value)
    }

    fn using_public_server(&self) -> bool {
        crate::using_public_server()
    }

    fn is_incoming_only(&self) -> bool {
        hbb_common::config::is_incoming_only()
    }

    pub fn is_outgoing_only(&self) -> bool {
        hbb_common::config::is_outgoing_only()
    }

    pub fn is_custom_client(&self) -> bool {
        crate::common::is_custom_client()
    }

    pub fn is_disable_settings(&self) -> bool {
        hbb_common::config::is_disable_settings()
    }

    pub fn is_disable_account(&self) -> bool {
        hbb_common::config::is_disable_account()
    }

    pub fn is_disable_installation(&self) -> bool {
        hbb_common::config::is_disable_installation()
    }

    pub fn is_disable_ab(&self) -> bool {
        hbb_common::config::is_disable_ab()
    }

    fn get_options(&self) -> Value {
        let hashmap: HashMap<String, String> =
            serde_json::from_str(&get_options()).unwrap_or_default();
        let mut m = Value::map();
        for (k, v) in hashmap {
            m.set_item(k, v);
        }
        m
    }

    fn test_if_valid_server(&self, host: String, test_with_proxy: bool) -> String {
        test_if_valid_server(host, test_with_proxy)
    }

    fn get_sound_inputs(&self) -> Value {
        Value::from_iter(get_sound_inputs())
    }

    fn set_options(&self, v: Value) {
        let mut m = HashMap::new();
        for (k, v) in v.items() {
            if let Some(k) = k.as_string() {
                if let Some(v) = v.as_string() {
                    if !v.is_empty() {
                        m.insert(k, v);
                    }
                }
            }
        }
        set_options(m);
    }

    fn set_option(&self, key: String, value: String) {
        set_option(key, value);
    }

    fn install_path(&mut self) -> String {
        install_path()
    }

    fn install_options(&self) -> String {
        install_options()
    }

    fn get_socks(&self) -> Value {
        Value::from_iter(get_socks())
    }

    fn set_socks(&self, proxy: String, username: String, password: String) {
        set_socks(proxy, username, password)
    }

    fn is_installed(&self) -> bool {
        is_installed()
    }

    fn get_supported_privacy_mode_impls(&self) -> String {
        serde_json::to_string(&crate::privacy_mode::get_supported_privacy_mode_impl())
            .unwrap_or_default()
    }

    fn is_root(&self) -> bool {
        is_root()
    }

    fn is_release(&self) -> bool {
        #[cfg(not(debug_assertions))]
        return true;
        #[cfg(debug_assertions)]
        return false;
    }

    fn is_share_rdp(&self) -> bool {
        is_share_rdp()
    }

    fn set_share_rdp(&self, _enable: bool) {
        set_share_rdp(_enable);
    }

    fn is_installed_lower_version(&self) -> bool {
        is_installed_lower_version()
    }

    fn closing(&mut self, x: i32, y: i32, w: i32, h: i32) {
        crate::server::input_service::fix_key_down_timeout_at_exit();
        LocalConfig::set_size(x, y, w, h);
    }

    fn get_size(&mut self) -> Value {
        let s = LocalConfig::get_size();
        let mut v = Vec::new();
        v.push(s.0);
        v.push(s.1);
        v.push(s.2);
        v.push(s.3);
        Value::from_iter(v)
    }

    fn get_mouse_time(&self) -> f64 {
        get_mouse_time()
    }

    fn check_mouse_time(&self) {
        check_mouse_time()
    }

    fn get_connect_status(&mut self) -> Value {
        let mut v = Value::array(0);
        let x = get_connect_status();
        v.push(x.status_num);
        v.push(x.key_confirmed);
        v.push(x.id);
        v
    }

    #[inline]
    fn get_peer_value(id: String, p: PeerConfig) -> Value {
        let values = vec![
            id,
            p.info.username.clone(),
            p.info.hostname.clone(),
            p.info.platform.clone(),
            p.options.get("alias").unwrap_or(&"".to_owned()).to_owned(),
        ];
        Value::from_iter(values)
    }

    fn get_peer(&self, id: String) -> Value {
        let c = get_peer(id.clone());
        Self::get_peer_value(id, c)
    }

    fn get_fav(&self) -> Value {
        Value::from_iter(get_fav())
    }

    fn store_fav(&self, fav: Value) {
        let mut tmp = vec![];
        fav.values().for_each(|v| {
            if let Some(v) = v.as_string() {
                if !v.is_empty() {
                    tmp.push(v);
                }
            }
        });
        store_fav(tmp);
    }

    fn get_recent_sessions(&mut self) -> Value {
        // to-do: limit number of recent sessions, and remove old peer file
        let peers: Vec<Value> = PeerConfig::peers(None)
            .drain(..)
            .map(|p| Self::get_peer_value(p.0, p.2))
            .collect();
        Value::from_iter(peers)
    }

    fn get_icon(&mut self) -> String {
        get_icon()
    }

    fn remove_peer(&mut self, id: String) {
        PeerConfig::remove(&id);
    }

    fn remove_discovered(&mut self, id: String) {
        remove_discovered(id);
    }

    fn send_wol(&mut self, id: String) {
        crate::lan::send_wol(id)
    }

    fn new_remote(&mut self, id: String, remote_type: String, force_relay: bool) {
        new_remote(id, remote_type, force_relay)
    }

    fn is_process_trusted(&mut self, _prompt: bool) -> bool {
        is_process_trusted(_prompt)
    }

    fn is_can_screen_recording(&mut self, _prompt: bool) -> bool {
        is_can_screen_recording(_prompt)
    }

    fn is_installed_daemon(&mut self, _prompt: bool) -> bool {
        is_installed_daemon(_prompt)
    }

    fn get_error(&mut self) -> String {
        get_error()
    }

    fn is_login_wayland(&mut self) -> bool {
        is_login_wayland()
    }

    fn current_is_wayland(&mut self) -> bool {
        current_is_wayland()
    }

    fn get_software_update_url(&self) -> String {
        crate::SOFTWARE_UPDATE_URL.lock().unwrap().clone()
    }

    fn get_new_version(&self) -> String {
        get_new_version()
    }

    fn get_version(&self) -> String {
        get_version()
    }

    fn get_fingerprint(&self) -> String {
        get_fingerprint()
    }

    fn get_app_name(&self) -> String {
        get_app_name()
    }

    fn get_software_ext(&self) -> String {
        #[cfg(windows)]
        let p = "exe";
        #[cfg(target_os = "macos")]
        let p = "dmg";
        #[cfg(target_os = "linux")]
        let p = "deb";
        p.to_owned()
    }

    fn get_software_store_path(&self) -> String {
        let mut p = std::env::temp_dir();
        let name = crate::SOFTWARE_UPDATE_URL
            .lock()
            .unwrap()
            .split("/")
            .last()
            .map(|x| x.to_owned())
            .unwrap_or(crate::get_app_name());
        p.push(name);
        format!("{}.{}", p.to_string_lossy(), self.get_software_ext())
    }

    fn create_shortcut(&self, _id: String) {
        #[cfg(windows)]
        create_shortcut(_id)
    }

    fn discover(&self) {
        std::thread::spawn(move || {
            allow_err!(crate::lan::discover());
        });
    }

    fn get_lan_peers(&self) -> String {
        // let peers = get_lan_peers()
        //     .into_iter()
        //     .map(|mut peer| {
        //         (
        //             peer.remove("id").unwrap_or_default(),
        //             peer.remove("username").unwrap_or_default(),
        //             peer.remove("hostname").unwrap_or_default(),
        //             peer.remove("platform").unwrap_or_default(),
        //         )
        //     })
        //     .collect::<Vec<(String, String, String, String)>>();
        serde_json::to_string(&get_lan_peers()).unwrap_or_default()
    }

    fn get_uuid(&self) -> String {
        get_uuid()
    }

    fn open_url(&self, url: String) {
        #[cfg(windows)]
        let p = "explorer";
        #[cfg(target_os = "macos")]
        let p = "open";
        #[cfg(target_os = "linux")]
        let p = if std::path::Path::new("/usr/bin/firefox").exists() {
            "firefox"
        } else {
            "xdg-open"
        };
        allow_err!(std::process::Command::new(p).arg(url).spawn());
    }

    fn change_id(&self, id: String) {
        reset_async_job_status();
        let old_id = self.get_id();
        change_id_shared(id, old_id);
    }

    fn http_request(&self, url: String, method: String, body: Option<String>, header: String) {
        http_request(url, method, body, header)
    }

    fn post_request(&self, url: String, body: String, header: String) {
        post_request(url, body, header)
    }

    fn is_ok_change_id(&self) -> bool {
        hbb_common::machine_uid::get().is_ok()
    }

    fn get_async_job_status(&self) -> String {
        get_async_job_status()
    }

    fn get_http_status(&self, url: String) -> Option<String> {
        get_async_http_status(url)
    }

    fn t(&self, name: String) -> String {
        crate::client::translate(name)
    }

    fn is_xfce(&self) -> bool {
        crate::platform::is_xfce()
    }

    fn get_api_server(&self) -> String {
        get_api_server()
    }

    fn has_hwcodec(&self) -> bool {
        has_hwcodec()
    }

    fn has_vram(&self) -> bool {
        has_vram()
    }

    fn get_langs(&self) -> String {
        get_langs()
    }

    fn video_save_directory(&self, root: bool) -> String {
        video_save_directory(root)
    }

    fn handle_relay_id(&self, id: String) -> String {
        handle_relay_id(&id).to_owned()
    }

    fn get_login_device_info(&self) -> String {
        get_login_device_info_json()
    }

    fn support_remove_wallpaper(&self) -> bool {
        support_remove_wallpaper()
    }

    fn has_valid_2fa(&self) -> bool {
        has_valid_2fa()
    }

    fn generate2fa(&self) -> String {
        generate2fa()
    }

    pub fn verify2fa(&self, code: String) -> bool {
        verify2fa(code)
    }

    fn verify_login(&self, raw: String, id: String) -> bool {
        crate::verify_login(&raw, &id)
    }

    fn generate_2fa_img_src(&self, data: String) -> String {
        let v = qrcode_generator::to_png_to_vec(data, qrcode_generator::QrCodeEcc::Low, 128)
            .unwrap_or_default();
        let s = hbb_common::sodiumoxide::base64::encode(
            v,
            hbb_common::sodiumoxide::base64::Variant::Original,
        );
        format!("data:image/png;base64,{s}")
    }

    pub fn check_hwcodec(&self) {
        check_hwcodec()
    }

    fn is_option_fixed(&self, key: String) -> bool {
        crate::ui_interface::is_option_fixed(&key)
    }

    fn get_builtin_option(&self, key: String) -> String {
        crate::ui_interface::get_builtin_option(&key)
    }

    fn is_remote_modify_enabled_by_control_permissions(&self) -> String {
        match crate::ui_interface::is_remote_modify_enabled_by_control_permissions() {
            Some(true) => "true",
            Some(false) => "false",
            None => "",
        }
        .to_string()
    }
}

impl sciter::EventHandler for UI {
    sciter::dispatch_script_call! {
        fn t(String);
        fn get_api_server();
        fn is_xfce();
        fn using_public_server();
        fn is_custom_client();
        fn is_outgoing_only();
        fn is_incoming_only();
        fn is_disable_settings();
        fn is_disable_account();
        fn is_disable_installation();
        fn is_disable_ab();
        fn get_id();
        fn temporary_password();
        fn update_temporary_password();
        fn set_permanent_password(String);
        fn is_local_permanent_password_set();
        fn is_permanent_password_set();
        fn get_remote_id();
        fn set_remote_id(String);
        fn closing(i32, i32, i32, i32);
        fn get_size();
        fn new_remote(String, String, bool);
        fn send_wol(String);
        fn remove_peer(String);
        fn remove_discovered(String);
        fn get_connect_status();
        fn get_mouse_time();
        fn check_mouse_time();
        fn get_recent_sessions();
        fn get_peer(String);
        fn get_fav();
        fn store_fav(Value);
        fn recent_sessions_updated();
        fn get_icon();
        fn install_me(String, String);
        fn is_installed();
        fn get_supported_privacy_mode_impls();
        fn is_root();
        fn is_release();
        fn set_socks(String, String, String);
        fn get_socks();
        fn is_share_rdp();
        fn set_share_rdp(bool);
        fn is_installed_lower_version();
        fn install_path();
        fn install_options();
        fn goto_install();
        fn is_process_trusted(bool);
        fn is_can_screen_recording(bool);
        fn is_installed_daemon(bool);
        fn get_error();
        fn is_login_wayland();
        fn current_is_wayland();
        fn get_options();
        fn get_option(String);
        fn get_local_option(String);
        fn set_local_option(String, String);
        fn get_peer_option(String, String);
        fn peer_has_password(String);
        fn forget_password(String);
        fn set_peer_option(String, String, String);
        fn get_license();
        fn test_if_valid_server(String, bool);
        fn get_sound_inputs();
        fn set_options(Value);
        fn set_option(String, String);
        fn get_software_update_url();
        fn get_new_version();
        fn get_version();
        fn get_fingerprint();
        fn update_me(String);
        fn show_run_without_install();
        fn run_without_install();
        fn get_app_name();
        fn get_software_store_path();
        fn get_software_ext();
        fn open_url(String);
        fn change_id(String);
        fn get_async_job_status();
        fn post_request(String, String, String);
        fn is_ok_change_id();
        fn create_shortcut(String);
        fn discover();
        fn get_lan_peers();
        fn get_uuid();
        fn has_hwcodec();
        fn has_vram();
        fn get_langs();
        fn video_save_directory(bool);
        fn handle_relay_id(String);
        fn get_login_device_info();
        fn support_remove_wallpaper();
        fn has_valid_2fa();
        fn generate2fa();
        fn generate_2fa_img_src(String);
        fn verify2fa(String);
        fn check_hwcodec();
        fn verify_login(String, String);
        fn is_option_fixed(String);
        fn get_builtin_option(String);
        fn is_remote_modify_enabled_by_control_permissions();
    }
}

impl sciter::host::HostHandler for UIHostHandler {
    fn on_graphics_critical_failure(&mut self) {
        log::error!("Critical rendering error: e.g. DirectX gfx driver error. Most probably bad gfx drivers.");
    }
}

#[cfg(not(target_os = "linux"))]
fn get_sound_inputs() -> Vec<String> {
    let mut out = Vec::new();
    use cpal::traits::{DeviceTrait, HostTrait};
    let host = cpal::default_host();
    if let Ok(devices) = host.devices() {
        for device in devices {
            if device.default_input_config().is_err() {
                continue;
            }
            if let Ok(name) = device.name() {
                out.push(name);
            }
        }
    }
    out
}

#[cfg(target_os = "linux")]
fn get_sound_inputs() -> Vec<String> {
    crate::platform::linux::get_pa_sources()
        .drain(..)
        .map(|x| x.1)
        .collect()
}

// sacrifice some memory
pub fn value_crash_workaround(values: &[Value]) -> Arc<Vec<Value>> {
    let persist = Arc::new(values.to_vec());
    STUPID_VALUES.lock().unwrap().push(persist.clone());
    persist
}

pub fn get_icon() -> String {
    // 128x128
    #[cfg(target_os = "macos")]
    // 128x128 on 160x160 canvas, then shrink to 128, mac looks better with padding
    {
        "data:image/png;base64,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".into()
    }
    #[cfg(not(target_os = "macos"))] // 128x128 no padding
    {
        "data:image/png;base64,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".into()
    }
}

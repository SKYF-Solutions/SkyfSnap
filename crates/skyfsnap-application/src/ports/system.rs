//! System-level outbound ports for configuration, single-instance IPC, tray, hotkeys, and alias.

use std::sync::Arc;

use skyfsnap_domain::action::AppAction;
use skyfsnap_domain::settings::AppSettings;

use crate::error::AppResult;

/// Result of probing for an already-running primary `skyfSnap` daemon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SingleInstanceOutcome {
    /// Current process acquired primary ownership.
    Primary,
    /// An already-running instance received the forwarded action.
    ForwardedToExisting,
}

/// Callback invoked whenever a hotkey, tray menu item, or IPC trigger fires.
pub type ActionCallback<'a> = &'a mut dyn FnMut(AppAction);

/// Persistence port for loading and saving `AppSettings`.
pub trait ConfigRepositoryPort {
    fn load_or_default(&self) -> AppResult<AppSettings>;
    fn save(&self, settings: &AppSettings) -> AppResult<()>;
}

/// Port ensuring only one resident tray process runs and forwarding actions via fast IPC.
pub trait SingleInstancePort {
    fn acquire_or_forward(&self, action: AppAction) -> AppResult<SingleInstanceOutcome>;
}

/// Port managing the OS quick-launch `ss` alias (Windows App Paths / Start Menu, macOS Spotlight/CLI).
pub trait AliasRegistryPort {
    fn register_alias(&self) -> AppResult<String>;
    fn unregister_alias(&self) -> AppResult<String>;
}

/// Port for reclaiming unused working-set memory after interactive sessions finish.
pub trait MemoryTrimmerPort {
    fn trim_working_set(&self);
}

/// Port managing OS auto-start on user login (Windows Run registry / macOS LaunchAgent).
pub trait StartupPort {
    /// Whether an auto-start entry currently exists (it may have been created by an installer).
    fn is_launch_at_login_enabled(&self) -> AppResult<bool>;
    fn set_launch_at_login(&self, enabled: bool) -> AppResult<()>;
}

/// Callbacks injected into the Settings / Control Hub window.
pub struct SettingsCallbacks {
    pub on_save_settings: Arc<dyn Fn(AppSettings) -> AppResult<AppSettings> + Send + Sync>,
    pub on_register_alias: Arc<dyn Fn() -> AppResult<String> + Send + Sync>,
    pub on_unregister_alias: Arc<dyn Fn() -> AppResult<String> + Send + Sync>,
    pub on_trigger_action: Arc<dyn Fn(AppAction) + Send + Sync>,
}

/// Native Settings & Feature Control Hub window port.
pub trait SettingsWindowPort {
    fn open_settings(&self, current: AppSettings, callbacks: SettingsCallbacks);
}

/// Port hosting the native tray icon, global hotkey listeners, and IPC message pump.
pub trait TrayHostPort {
    fn run_event_loop(
        &self,
        settings: &AppSettings,
        initial_action: Option<AppAction>,
        on_action: ActionCallback<'_>,
    ) -> AppResult<()>;
}

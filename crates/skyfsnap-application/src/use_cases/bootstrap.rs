//! Use Case: Application bootstrap, single-instance coordination, and tray action dispatch.

use skyfsnap_domain::action::{AppAction, LaunchCommand};

use crate::error::AppResult;
use crate::ports::system::{
    AliasRegistryPort, ConfigRepositoryPort, MemoryTrimmerPort, SingleInstanceOutcome,
    SingleInstancePort, TrayHostPort,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BootstrapOutcome {
    /// Forwarded an action to an already-running background instance and exited.
    ForwardedToExisting(AppAction),
    /// Ran as primary daemon and exited cleanly.
    ExitedCleanly { actions_handled: usize },
    /// Ran an informational or alias management command and produced a user-facing message.
    CommandMessage(String),
}

pub struct BootstrapUseCase<'a, C, S, A, T, M>
where
    C: ConfigRepositoryPort,
    S: SingleInstancePort,
    A: AliasRegistryPort,
    T: TrayHostPort,
    M: MemoryTrimmerPort,
{
    config_repo: &'a C,
    single_instance: &'a S,
    alias_registry: &'a A,
    tray_host: &'a T,
    memory_trimmer: &'a M,
}

impl<'a, C, S, A, T, M> BootstrapUseCase<'a, C, S, A, T, M>
where
    C: ConfigRepositoryPort,
    S: SingleInstancePort,
    A: AliasRegistryPort,
    T: TrayHostPort,
    M: MemoryTrimmerPort,
{
    pub fn new(
        config_repo: &'a C,
        single_instance: &'a S,
        alias_registry: &'a A,
        tray_host: &'a T,
        memory_trimmer: &'a M,
    ) -> Self {
        Self {
            config_repo,
            single_instance,
            alias_registry,
            tray_host,
            memory_trimmer,
        }
    }

    pub fn execute(&self, command: LaunchCommand) -> AppResult<BootstrapOutcome> {
        self.execute_with_dispatcher(command, &mut |_action, _settings| {})
    }

    pub fn execute_with_dispatcher<F>(
        &self,
        command: LaunchCommand,
        on_dispatch: &mut F,
    ) -> AppResult<BootstrapOutcome>
    where
        F: FnMut(AppAction, &skyfsnap_domain::settings::AppSettings),
    {
        match command {
            LaunchCommand::ShowVersion => Ok(BootstrapOutcome::CommandMessage(format!(
                "{} v{} — {}",
                skyfsnap_domain::APP_NAME,
                skyfsnap_domain::APP_VERSION,
                skyfsnap_domain::APP_COPYRIGHT,
            ))),
            LaunchCommand::ShowHelp => Ok(BootstrapOutcome::CommandMessage(help_text())),
            LaunchCommand::RegisterAlias => {
                let msg = self.alias_registry.register_alias()?;
                Ok(BootstrapOutcome::CommandMessage(msg))
            }
            LaunchCommand::UnregisterAlias => {
                let msg = self.alias_registry.unregister_alias()?;
                Ok(BootstrapOutcome::CommandMessage(msg))
            }
            LaunchCommand::StartBackground => {
                self.start_resident(None, AppAction::Ping, on_dispatch)
            }
            LaunchCommand::RunOrTrigger(action) => {
                // If user passed `--quit` or `--ping` and no instance is running, do not spawn a daemon.
                let spawn_if_absent = !matches!(action, AppAction::Quit | AppAction::Ping);
                match self.single_instance.acquire_or_forward(action)? {
                    SingleInstanceOutcome::ForwardedToExisting => {
                        Ok(BootstrapOutcome::ForwardedToExisting(action))
                    }
                    SingleInstanceOutcome::Primary => {
                        if !spawn_if_absent {
                            return Ok(BootstrapOutcome::CommandMessage(
                                "skyfSnap is not currently running.".to_string(),
                            ));
                        }
                        self.start_primary_loop(Some(action), on_dispatch)
                    }
                }
            }
        }
    }

    fn start_resident<F>(
        &self,
        initial_action: Option<AppAction>,
        probe_action: AppAction,
        on_dispatch: &mut F,
    ) -> AppResult<BootstrapOutcome>
    where
        F: FnMut(AppAction, &skyfsnap_domain::settings::AppSettings),
    {
        match self.single_instance.acquire_or_forward(probe_action)? {
            SingleInstanceOutcome::ForwardedToExisting => {
                Ok(BootstrapOutcome::ForwardedToExisting(probe_action))
            }
            SingleInstanceOutcome::Primary => self.start_primary_loop(initial_action, on_dispatch),
        }
    }

    fn start_primary_loop<F>(
        &self,
        initial_action: Option<AppAction>,
        on_dispatch: &mut F,
    ) -> AppResult<BootstrapOutcome>
    where
        F: FnMut(AppAction, &skyfsnap_domain::settings::AppSettings),
    {
        let settings = self.config_repo.load_or_default()?;
        settings.validate()?;

        // Immediately trim initial startup pages before idling in the system tray.
        self.memory_trimmer.trim_working_set();

        let mut actions_handled: usize = 0;
        let trimmer = self.memory_trimmer;
        let mut handler = |action: AppAction| {
            actions_handled += 1;
            if action != AppAction::Quit {
                on_dispatch(action, &settings);
                // Reclaim working set after each action so idle RAM stays minimal.
                trimmer.trim_working_set();
            }
        };

        self.tray_host
            .run_event_loop(&settings, initial_action, &mut handler)?;

        Ok(BootstrapOutcome::ExitedCleanly { actions_handled })
    }
}

fn help_text() -> String {
    format!(
        "{name} v{ver} (quick alias: {alias}) — {copy}\n\
         Usage:\n  \
           ss [OPTION]\n\n\
         Options:\n  \
           -b, --background        Start resident in system tray\n  \
           -c, --capture           Trigger unified PrintScreen overlay (default)\n  \
           -l, --last              Re-capture last region\n  \
           -f, --fullscreen        Capture full virtual desktop\n  \
           -w, --window            Capture active window\n  \
           -r, --record            Start region video / GIF recording\n  \
           -s, --scroll            Start automated scrolling capture\n  \
           -p, --pin               Pin clipboard image to screen\n  \
           -o, --ocr               Run quick offline OCR / QR scan\n  \
           --settings              Open SkyfSnap Control Hub\n  \
           --register-alias        Register quick-launch 'ss' alias & launcher shortcut\n  \
           --unregister-alias      Remove quick-launch 'ss' alias\n  \
           -q, --quit              Shut down running background instance\n  \
           -v, --version           Print version & copyright\n  \
           -h, --help              Print this help",
        name = skyfsnap_domain::APP_NAME,
        ver = skyfsnap_domain::APP_VERSION,
        alias = skyfsnap_domain::APP_ALIAS,
        copy = skyfsnap_domain::APP_COPYRIGHT,
    )
}

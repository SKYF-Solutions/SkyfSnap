//! Use Case: Validate, persist, and apply live changes to `AppSettings` (including startup registration).

use skyfsnap_domain::settings::AppSettings;

use crate::error::AppResult;
use crate::ports::system::{ConfigRepositoryPort, StartupPort};

pub struct ManageSettingsUseCase<'a, C, S>
where
    C: ConfigRepositoryPort,
    S: StartupPort,
{
    config_repo: &'a C,
    startup: &'a S,
}

impl<'a, C, S> ManageSettingsUseCase<'a, C, S>
where
    C: ConfigRepositoryPort,
    S: StartupPort,
{
    pub fn new(config_repo: &'a C, startup: &'a S) -> Self {
        Self {
            config_repo,
            startup,
        }
    }

    pub fn load(&self) -> AppResult<AppSettings> {
        let mut settings = self.config_repo.load_or_default()?;
        // Installers register auto-start directly with the OS, so the OS state wins over the file.
        if let Ok(enabled) = self.startup.is_launch_at_login_enabled() {
            settings.launch_at_login = enabled;
        }
        settings.validate()?;
        Ok(settings)
    }

    /// Validate domain invariants, persist to config repository, and sync OS login startup flag.
    pub fn update(&self, updated: AppSettings) -> AppResult<AppSettings> {
        updated.validate()?;
        self.config_repo.save(&updated)?;
        // Only touch the OS entry on a real change, so an installer's entry is never repointed.
        if self.startup.is_launch_at_login_enabled()? != updated.launch_at_login {
            self.startup.set_launch_at_login(updated.launch_at_login)?;
        }
        Ok(updated)
    }
}

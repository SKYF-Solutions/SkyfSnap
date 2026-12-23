//! Use Case: Register and unregister the quick-launch `ss` alias.

use crate::error::AppResult;
use crate::ports::system::AliasRegistryPort;

pub struct ManageAliasUseCase<'a, A: AliasRegistryPort> {
    alias_registry: &'a A,
}

impl<'a, A: AliasRegistryPort> ManageAliasUseCase<'a, A> {
    pub fn new(alias_registry: &'a A) -> Self {
        Self { alias_registry }
    }

    pub fn register(&self) -> AppResult<String> {
        self.alias_registry.register_alias()
    }

    pub fn unregister(&self) -> AppResult<String> {
        self.alias_registry.unregister_alias()
    }
}

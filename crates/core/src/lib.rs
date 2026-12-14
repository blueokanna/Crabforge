#[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
compile_error!("Crabforge supports Windows, Linux, and macOS only");

// These config values are plain JSON strings. Keep the wire names and legacy
// aliases in one place for settings, relay discovery and existing CLI callers.
macro_rules! string_enum {
    ($(#[$attr:meta])* pub enum $name:ident { $( $(#[$variant_attr:meta])* $variant:ident => $wire:literal $(| $alias:literal)* ),+ $(,)? }) => {
        $(#[$attr])*
        pub enum $name {
            $( $(#[$variant_attr])* $variant ),+
        }

        impl $name {
            pub(crate) fn wire_value(&self) -> &'static str {
                match self { $( Self::$variant => $wire, )+ }
            }
            fn from_wire(value: &str) -> Option<Self> {
                match value { $( $wire $(| $alias)* => Some(Self::$variant), )+ _ => None }
            }
        }

        impl nextjson::NsonSchema for $name {
            const SCHEMA: nextjson::TypeSchema = nextjson::TypeSchema::Str;
        }
        impl nextjson::NsonSerialize for $name {
            fn nextencode<E: nextjson::FormatEncoder>(&self, encoder: &mut E) -> Result<(), E::Error> {
                encoder.write_str(self.wire_value())
            }
        }
        impl<'de> nextjson::NsonDeserialize<'de> for $name {
            fn nextdecode_into<D: nextjson::FormatDecoder<'de>>(decoder: &mut D, slot: &mut nextjson::DecodeSlot<Self>) -> Result<(), D::Error> {
                let value = decoder.string()?;
                let parsed = Self::from_wire(&value).ok_or_else(|| nextjson::Error::custom(concat!("invalid ", stringify!($name))))?;
                slot.write(parsed);
                Ok(())
            }
        }
    };
}

pub mod agent_files;
pub mod agents;
mod anthropic_auth;
pub mod antigravity_subscription;
mod aws;
mod backup_store;
pub mod backup_sync;
mod bedrock;
pub mod catalog;
pub mod claude_plugins;
pub mod client_setup;
pub mod codex_subscription;
pub mod config;
pub mod environment;
mod exchange;
pub mod fast_tools;
pub mod gateway;
pub mod hooks;
pub mod json;
mod local_secret;
mod mcp_stdio;
mod media;
pub mod memory;
mod model_name;
mod native_settings;
pub mod offline;
pub mod offline_agent;
mod opencode;
pub mod peer;
pub mod plugin_bundles;
mod preferences;
mod process_group;
pub mod project_instructions;
pub mod project_mcp;
mod quota;
pub mod redaction;
pub mod routing_plugins;
pub mod rules;
pub mod service;
pub mod sessions;
pub mod settings_mcp;
pub mod skills;
pub mod subscription_plugins;
mod timestamps;
pub mod toml_config;
mod translate;
mod upstream;
pub mod usage;
mod vertex;
pub mod webchat;

pub const APP_ID: &str = "com.blue.crabforge";
pub const VERSION: &str = env!("CARGO_PKG_VERSION");
pub(crate) const USER_AGENT: &str = concat!("crabforge/", env!("CARGO_PKG_VERSION"));

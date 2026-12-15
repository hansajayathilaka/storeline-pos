//! `sl-adapter-tauri` — the Tauri command layer (backend plan §4.6, tech-stack §4).
//!
//! [`sl_contract::for_each_command!`] generates one `#[tauri::command]` per contract
//! command, named exactly like the command (`auth_login`, `items_search`, …). Each
//! one calls the same `sl-app` method as the HTTP route, through [`dispatch::run`],
//! so permissions, validation and error codes are identical over both adapters.
//!
//! The UI calls `invoke("<command>", { req })`. Session tokens never reach the
//! webview: [`ApiState`] keeps them (see [`state`]).
//!
//! This crate depends on `tauri` with default features off, so it compiles and
//! its tests run without a display. The window and webview live in `src-tauri`.

pub mod dispatch;
pub mod state;

pub use dispatch::{api_error, internal_error};
pub use state::ApiState;

use sl_contract::Access;
use sl_contract::dto::*;

/// Generates the command functions, [`HANDLER_NAMES`] and [`invoke_handler`].
macro_rules! tauri_commands {
    ($( ($name:ident, $req:ident, $res:ident, $access:ident) ),* $(,)?) => {
        $(
            #[doc = concat!("The `", stringify!($name), "` command (`sl-app` `", stringify!($name), "`).")]
            #[tauri::command]
            async fn $name(
                state: tauri::State<'_, ApiState>,
                req: Option<serde_json::Value>,
            ) -> Result<serde_json::Value, sl_contract::ApiError> {
                dispatch::run::<$req, $res, _>(
                    &state,
                    stringify!($name),
                    Access::$access,
                    req,
                    |app, ctx, req| app.$name(ctx, req),
                )
                .await
            }
        )*

        /// Every command name, in contract order (one per generated handler).
        pub const HANDLER_NAMES: &[&str] = &[ $( stringify!($name), )* ];

        /// The handler for `tauri::Builder::invoke_handler`, with every command registered.
        pub fn invoke_handler<R: tauri::Runtime>()
        -> impl Fn(tauri::ipc::Invoke<R>) -> bool + Send + Sync + 'static {
            tauri::generate_handler![ $( $name ),* ]
        }
    };
}

sl_contract::for_each_command!(tauri_commands);

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn handler_names_are_unique_snake_case() {
        let names: BTreeSet<&str> = HANDLER_NAMES.iter().copied().collect();
        assert_eq!(
            names.len(),
            HANDLER_NAMES.len(),
            "handler names must be unique"
        );
        for name in HANDLER_NAMES {
            assert!(
                name.chars().all(|c| c.is_ascii_lowercase() || c == '_'),
                "{name}"
            );
        }
    }

    #[test]
    fn every_contract_command_has_a_handler() {
        let mut contract: Vec<&str> = sl_contract::COMMANDS.iter().map(|c| c.name).collect();
        let mut handlers: Vec<&str> = HANDLER_NAMES.to_vec();
        contract.sort_unstable();
        handlers.sort_unstable();
        assert_eq!(contract, handlers);
    }
}

//! `sl-adapter-tauri` — one `#[tauri::command]` per contract command (placeholder).
//!
//! The real command generation lands in slice 8, before the M0 exit demo
//! (see `docs/04-plan/backend-m0-m2-plan.md` §4.6). This crate deliberately has
//! **no `tauri` dependency** so CI stays fast, but it proves the command list
//! expands into the handler names that slice 8's macro will emit (each named
//! `handle_<command>`, calling `App::<command>` through the shared [`Ctx`]).

use sl_contract::{Access, for_each_command};

/// The command list as `(name, access)` pairs, in contract order — the shape the
/// slice-8 command macro will walk to generate one Tauri handler each.
macro_rules! handler_names {
    ($( ($name:ident, $req:ident, $res:ident, $access:ident) ),* $(,)?) => {
        /// One entry per contract command.
        pub const HANDLERS: &[(&str, Access)] = &[
            $( (stringify!($name), Access::$access), )*
        ];
    };
}

for_each_command!(handler_names);

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn every_command_has_a_handler_name() {
        let names: BTreeSet<&str> = HANDLERS.iter().map(|(n, _)| *n).collect();
        assert_eq!(names.len(), HANDLERS.len(), "handler names must be unique");
        for (name, _) in HANDLERS {
            assert!(
                name.chars().all(|c| c.is_ascii_lowercase() || c == '_'),
                "{name}"
            );
        }
    }

    #[test]
    fn handler_names_match_contract_commands() {
        let mut contract: Vec<&str> = sl_contract::COMMANDS.iter().map(|c| c.name).collect();
        let mut handlers: Vec<&str> = HANDLERS.iter().map(|(n, _)| *n).collect();
        contract.sort_unstable();
        handlers.sort_unstable();
        assert_eq!(contract, handlers);
    }
}

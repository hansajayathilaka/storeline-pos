//! `xtask` — workspace build helper: dependency-direction checks and local CI.

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

mod check_deps;
mod check_migrations;
mod check_tauri;
mod ci;
mod codegen;
mod release;
mod seed_export;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let cmd = args.first().map(String::as_str).unwrap_or("help");
    let result = match cmd {
        "check-deps" => check_deps::run(),
        "check-migrations" => check_migrations::run(),
        "check-tauri" => check_tauri::run(),
        "ci" => ci::run(),
        "codegen" => codegen::run(&args[1..]),
        "release" => release::run_release(&args[1..]),
        "seed-export" => seed_export::run(&args[1..]),
        "help" | "--help" | "-h" => {
            print_help();
            Ok(())
        }
        other => {
            eprintln!("xtask: unknown command `{other}`");
            print_help();
            std::process::exit(2);
        }
    };
    if let Err(err) = result {
        eprintln!("xtask: {err:#}");
        std::process::exit(1);
    }
}

fn print_help() {
    println!(
        "Storeline build helper\n\
         \n\
         USAGE: cargo xtask <command>\n\
         \n\
         COMMANDS:\n\
         \x20 check-deps        verify workspace dependency direction\n\
         \x20 check-migrations  verify applied migrations are unchanged since main\n\
         \x20 check-tauri       verify the desktop shell permissions match sl-contract (after a build)\n\
         \x20 ci                run local CI (fmt, clippy, check-deps, check-migrations,\n\
         \x20                   seed-export --check, nextest)\n\
         \x20 release          build UI + sl-server + sl-cli and package for this OS into\n\
         \x20                   target/release-artifacts/ (--dry-run, --skip-ui, --version <v>)\n\
         \x20 seed-export       regenerate the seed fixture (--check: only verify it)\n"
    );
}

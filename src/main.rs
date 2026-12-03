// Release builds are a GUI app with no console window.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod backup;
mod bobs_buddy;
mod cards;
mod counter_cards;
mod counters;
mod deckstring;
mod game;
mod hdt_import;
mod logs;
mod mulligan;
mod platform;
mod pools;
mod power;
mod record;
mod replay;
mod secrets;
mod settings;
mod store;
mod tracker;
mod ui;
mod update;
mod watcher;

use std::path::PathBuf;

const HELP: &str = "\
hs-tracker: a Hearthstone deck tracker overlay

USAGE:
    hs-tracker [OPTIONS]

OPTIONS:
    --deck <CODE>        Start with this deck code (otherwise the last deck used,
                         or the one Hearthstone logs when you queue)
    --hs-dir <DIR>       Hearthstone install folder, if not in a standard place
    --power-log <FILE>   Follow this Power.log instead of finding the current one
    --replay <FILE>      Print what the tracker sees in a Power.log, then exit
    -h, --help           Show this help
";

#[derive(Default)]
struct Args {
    deck: Option<String>,
    hs_dir: Option<PathBuf>,
    power_log: Option<PathBuf>,
    replay: Option<PathBuf>,
}

fn parse_args() -> Result<Args, String> {
    let mut args = Args::default();
    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        let mut value = || it.next().ok_or_else(|| format!("{arg} needs a value"));
        match arg.as_str() {
            "--deck" => args.deck = Some(value()?),
            "--hs-dir" => args.hs_dir = Some(value()?.into()),
            "--power-log" => args.power_log = Some(value()?.into()),
            "--replay" => args.replay = Some(value()?.into()),
            "-h" | "--help" => {
                print!("{HELP}");
                std::process::exit(0);
            }
            other => return Err(format!("unknown option {other}\n\n{HELP}")),
        }
    }
    Ok(args)
}

fn main() {
    let args = parse_args().unwrap_or_else(|e| {
        eprintln!("{e}");
        std::process::exit(2);
    });

    update::clean_up();

    if let Some(path) = &args.replay {
        if let Err(e) = replay::run(path, args.deck.as_deref()) {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }

    let opts = watcher::Options { hs_dir: args.hs_dir, power_log: args.power_log };
    if let Err(e) = ui::run(opts, args.deck) {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

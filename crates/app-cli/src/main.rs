//! Thin CLI entrypoint (`L2`) wiring `app-infra` adapters into pure `app-core` logic.

use std::env;
use std::process::ExitCode;

use app_core::{BudgetLedger, LedgerStore};
use app_infra::InMemoryLedgerStore;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CliCommand {
    Help,
    Reserve { cap_cents: u64, cost_cents: u64 },
}

fn parse_args(args: &[String]) -> Result<CliCommand, String> {
    let Some(cmd) = args.first().map(String::as_str) else {
        return Ok(CliCommand::Help);
    };
    match cmd {
        "help" | "--help" | "-h" => Ok(CliCommand::Help),
        "reserve" => {
            if args.len() != 3 {
                return Err("usage: app-cli reserve <cap_cents> <cost_cents>".to_owned());
            }
            let cap_cents: u64 = args[1]
                .parse()
                .map_err(|e| format!("invalid cap_cents `{}`: {e}", args[1]))?;
            let cost_cents: u64 = args[2]
                .parse()
                .map_err(|e| format!("invalid cost_cents `{}`: {e}", args[2]))?;
            Ok(CliCommand::Reserve {
                cap_cents,
                cost_cents,
            })
        }
        other => Err(format!("unknown subcommand `{other}` (try `--help`)")),
    }
}

fn run(args: &[String]) -> Result<(), String> {
    match parse_args(args)? {
        CliCommand::Help => {
            println!("Usage: app-cli <reserve <cap_cents> <cost_cents> | --help>");
            Ok(())
        }
        CliCommand::Reserve {
            cap_cents,
            cost_cents,
        } => {
            let mut store = InMemoryLedgerStore::new(BudgetLedger::new(cap_cents));
            let accepted =
                app_core::reserve_and_persist(&mut store, cost_cents).map_err(|e| e.to_string())?;
            let final_ledger = store.load().map_err(|e| e.to_string())?;
            println!(
                "accepted={accepted} spent_cents={} cap_cents={}",
                final_ledger.spent_cents(),
                final_ledger.cap_cents()
            );
            Ok(())
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_args_handles_help_valid_reserve_and_errors() {
        assert_eq!(parse_args(&[]), Ok(CliCommand::Help));
        assert_eq!(parse_args(&["--help".to_owned()]), Ok(CliCommand::Help));
        assert_eq!(
            parse_args(&["reserve".to_owned(), "100".to_owned(), "40".to_owned()]),
            Ok(CliCommand::Reserve {
                cap_cents: 100,
                cost_cents: 40,
            })
        );
        assert!(parse_args(&["reserve".to_owned(), "100".to_owned()]).is_err());
        assert!(parse_args(&["bogus".to_owned()]).is_err());
    }
}

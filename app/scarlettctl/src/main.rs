//! Read-only stock Solo observations and a simulated live-guitar switch.
#![forbid(unsafe_code)]
mod profile;
mod simulation;
mod status;

use profile::{Graph, Observation, Outcome, Setting, switch};
use simulation::Solo;
use std::ffi::OsString;
use std::fmt;
use std::process::ExitCode;
use std::sync::{Mutex, PoisonError};

const USAGE: &str = "Usage: scarlettctl status
       scarlettctl profile live-guitar --simulate [SCENARIO]
status compares stock ALSA controls, the running graph clock and the reference session's direct guitar links.
The profile command uses a fresh simulated Solo; no audio device or session is opened.
Scenarios: ready (default), matched, recording, recording-matched, recording-unknown, contended,
           unsupported, unreadable, route-failure, ignored-write, rollback-failure, disconnect";

fn on_off(value: Option<bool>) -> &'static str {
    match value {
        Some(true) => "on",
        Some(false) => "off",
        None => "unknown",
    }
}

impl fmt::Display for Graph {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "rate={} quantum={} ch2-to-ardour={} mic-in-guitar={}",
            self.rate,
            self.quantum,
            on_off(Some(self.guitar_to_ardour)),
            on_off(Some(self.mic_in_guitar))
        )
    }
}

impl fmt::Display for Observation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "inst={} direct-monitor={} ",
            on_off(self.inst),
            on_off(self.direct_monitor)
        )?;
        match self.graph {
            Some(graph) => write!(f, "{graph}"),
            None => f.write_str(
                "rate=unknown quantum=unknown ch2-to-ardour=unknown mic-in-guitar=unknown",
            ),
        }
    }
}

fn simulate(case: &str, solo: Solo) -> ExitCode {
    let owner = Mutex::new(solo);
    // The contended fixture holds the same lease another switch would need.
    let held = if case == "contended" {
        owner.try_lock().ok()
    } else {
        None
    };
    let outcome = switch(&owner);
    drop(held);
    println!("simulation=live-guitar");
    for attempt in owner
        .into_inner()
        .unwrap_or_else(PoisonError::into_inner)
        .attempts
    {
        match attempt {
            Setting::Inst(on) | Setting::DirectMonitor(on) => {
                println!("attempt {}={}", attempt.name(), on_off(Some(on)));
            }
            Setting::Graph(graph) => println!("attempt graph {graph}"),
        }
    }
    match outcome {
        Outcome::Verified(after) => {
            println!("result=verified\nafter: {after}");
            return ExitCode::SUCCESS;
        }
        Outcome::Busy => println!("result=busy"),
        Outcome::Unsupported => println!("result=unsupported"),
        Outcome::Unavailable => println!("result=unavailable"),
        Outcome::Failed {
            step,
            before,
            after,
        } => {
            let recovery = if before == after {
                "restored"
            } else {
                "incomplete"
            };
            println!(
                "result=failed step={step} recovery={recovery}\nbefore: {before}\nafter: {after}"
            );
        }
    }
    ExitCode::FAILURE
}

fn main() -> ExitCode {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    match args.as_slice() {
        [command] if command == "status" => return status::run(),
        [help] if help == "--help" || help == "-h" => {
            println!("{USAGE}");
            return ExitCode::SUCCESS;
        }
        [profile, name, flag, rest @ ..]
            if profile == "profile" && name == "live-guitar" && flag == "--simulate" =>
        {
            let case = match rest {
                [] => Some("ready"),
                [one] => one.to_str(),
                _ => None,
            };
            if let Some(name) = case
                && let Some(solo) = Solo::scenario(name)
            {
                return simulate(name, solo);
            }
        }
        _ => (),
    }
    eprintln!("{USAGE}");
    ExitCode::from(2)
}

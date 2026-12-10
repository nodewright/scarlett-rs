//! Read-only stock Solo observations and simulated musician profile switches.
#![forbid(unsafe_code)]
mod profile;
mod simulation;
mod status;

use profile::{Graph, Observation, Outcome, Profile, Quantum, Setting, restore, switch};
use simulation::Solo;
use std::ffi::OsString;
use std::fmt;
use std::process::ExitCode;
use std::sync::{Mutex, PoisonError};

const USAGE: &str = "Usage: scarlettctl status
       scarlettctl profile live-guitar [--quantum 128|64] --simulate [SCENARIO]
       scarlettctl profile di-recording [--quantum 128|64] --simulate [SCENARIO]
       scarlettctl profile voice-restore [--air on|off] [--restore] --simulate [SCENARIO]
status compares stock ALSA controls, the running graph clock and the reference session's direct guitar links.
The profile commands use a fresh simulated Solo; no audio device or session is opened.
Scenarios: ready (default), matched, recording, recording-matched, recording-unknown, contended,
           unsupported, unreadable, route-failure, ignored-write, rollback-failure, disconnect
Restore scenarios (voice-restore --restore): restore-busy, restore-unknown, restore-failure, restore-disconnect";

pub(crate) fn on_off(value: Option<bool>) -> &'static str {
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

struct ProfileObservation(Profile, Observation);

impl fmt::Display for ProfileObservation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (label, primary) = if self.0.controls_air() {
            ("air", self.1.air)
        } else {
            ("inst", self.1.inst)
        };
        write!(
            f,
            "{label}={} direct-monitor={} ",
            on_off(primary),
            on_off(self.1.direct_monitor)
        )?;
        match self.1.graph {
            Some(graph) => write!(f, "{graph}"),
            None => f.write_str(
                "rate=unknown quantum=unknown ch2-to-ardour=unknown mic-in-guitar=unknown",
            ),
        }
    }
}

fn print_attempt(prefix: &str, attempt: Setting) {
    match attempt {
        Setting::Air(on) | Setting::Inst(on) | Setting::DirectMonitor(on) => {
            println!("{prefix} {}={}", attempt.name(), on_off(Some(on)));
        }
        Setting::Graph(graph) => println!("{prefix} graph {graph}"),
    }
}

fn report_outcome(key: &str, ok_state: &str, profile: Profile, outcome: &Outcome) -> bool {
    match *outcome {
        Outcome::Verified { after, .. } => {
            println!(
                "{key}=verified\n{ok_state}: {}",
                ProfileObservation(profile, after)
            );
            true
        }
        Outcome::Busy => {
            println!("{key}=busy");
            false
        }
        Outcome::Unsupported => {
            println!("{key}=unsupported");
            false
        }
        Outcome::Unavailable => {
            println!("{key}=unavailable");
            false
        }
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
                "{key}=failed step={step} recovery={recovery}\nbefore: {}\nafter: {}",
                ProfileObservation(profile, before),
                ProfileObservation(profile, after)
            );
            false
        }
    }
}

fn simulate(profile: Profile, case: &str, restore_after: bool, solo: Solo) -> ExitCode {
    let owner = Mutex::new(solo);
    // The contended fixture holds the same lease another switch would need.
    let held = (case == "contended")
        .then(|| owner.try_lock().ok())
        .flatten();
    let outcome = switch(&owner, profile);
    drop(held);

    let switch_attempts_end = owner
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .attempts
        .len();

    let restore_outcome = if restore_after && let Outcome::Verified { original, .. } = outcome {
        if let Ok(mut guard) = owner.lock() {
            guard.begin_restore(original);
        }
        Some(restore(&owner, profile, original))
    } else {
        None
    };

    let solo = owner.into_inner().unwrap_or_else(PoisonError::into_inner);
    println!("simulation={}", profile.name());
    for &attempt in &solo.attempts[..switch_attempts_end] {
        print_attempt("attempt", attempt);
    }

    let switch_ok = report_outcome("result", "after", profile, &outcome);

    for &attempt in &solo.attempts[switch_attempts_end..] {
        print_attempt("restore attempt", attempt);
    }

    let restore_ok =
        restore_outcome.is_none_or(|res| report_outcome("restore", "restored", profile, &res));

    if switch_ok && restore_ok {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn parse_guitar_or_di(mut rest: &[String], is_di: bool) -> Option<(Profile, &str, bool)> {
    let mut quantum = Quantum::Q128;
    if let [flag, value, tail @ ..] = rest
        && flag == "--quantum"
    {
        quantum = match value.as_str() {
            "128" => Quantum::Q128,
            "64" => Quantum::Q64,
            _ => return None,
        };
        rest = tail;
    }
    let case = match rest {
        [sim] if sim == "--simulate" => "ready",
        [sim, name] if sim == "--simulate" => name.as_str(),
        _ => return None,
    };
    let profile = if is_di {
        Profile::DiRecording { quantum }
    } else {
        Profile::LiveGuitar { quantum }
    };
    Some((profile, case, false))
}

fn parse_voice_restore(mut rest: &[String]) -> Option<(Profile, &str, bool)> {
    let mut air = false;
    let mut restore_after = false;
    let mut seen_air = false;
    while let Some(arg) = rest.first() {
        match arg.as_str() {
            "--air" if !seen_air => {
                let value = rest.get(1)?;
                air = match value.as_str() {
                    "on" => true,
                    "off" => false,
                    _ => return None,
                };
                seen_air = true;
                rest = &rest[2..];
            }
            "--restore" if !restore_after => {
                restore_after = true;
                rest = &rest[1..];
            }
            "--simulate" => break,
            _ => return None,
        }
    }
    let case = match rest {
        [sim] if sim == "--simulate" => "ready",
        [sim, name] if sim == "--simulate" => name.as_str(),
        _ => return None,
    };
    Some((Profile::VoiceRestore { air }, case, restore_after))
}

fn parse_profile_args(args: &[String]) -> Option<(Profile, &str, bool)> {
    let [cmd, name, rest @ ..] = args else {
        return None;
    };
    if cmd != "profile" {
        return None;
    }
    match name.as_str() {
        "live-guitar" => parse_guitar_or_di(rest, false),
        "di-recording" => parse_guitar_or_di(rest, true),
        "voice-restore" => parse_voice_restore(rest),
        _ => None,
    }
}

fn main() -> ExitCode {
    let raw: Vec<OsString> = std::env::args_os().skip(1).collect();
    if let [help] = raw.as_slice()
        && (help == "--help" || help == "-h")
    {
        println!("{USAGE}");
        return ExitCode::SUCCESS;
    }
    if let [cmd] = raw.as_slice()
        && cmd == "status"
    {
        return status::run();
    }
    if let Some(args) = raw
        .iter()
        .map(|s| s.to_str().map(str::to_owned))
        .collect::<Option<Vec<String>>>()
        && let Some((profile, case, restore_after)) = parse_profile_args(&args)
        && let Some(solo) = Solo::scenario_for(profile, case, restore_after)
    {
        return simulate(profile, case, restore_after, solo);
    }
    eprintln!("{USAGE}");
    ExitCode::from(2)
}

//! A point-in-time comparison; this code has no setter or recording admission API.
mod graph;

use crate::on_off;
use crate::profile::LIVE_GRAPH;
use graph::{Node, Route, Scene};
use serde_json::Value;
use std::process::{Command, ExitCode};

fn read_tool(tool: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(tool)
        .args(args)
        .env("LC_ALL", "C")
        .output()
        .ok()?;
    output
        .status
        .success()
        .then(|| String::from_utf8(output.stdout).ok())?
}

fn read_scene() -> Option<Scene> {
    let dump: Vec<Value> = serde_json::from_str(&read_tool("pw-dump", &[])?).ok()?;
    graph::scene(&dump)
}

fn single_field<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let mut fields = text
        .lines()
        .filter_map(|line| line.trim().strip_prefix(prefix));
    let field = fields.next()?;
    fields.next().is_none().then_some(field)
}

fn attachment(scene: &Scene) -> Option<u64> {
    let properties = read_tool(
        "udevadm",
        &[
            "info",
            "-q",
            "property",
            "-p",
            &format!("/sys/class/sound/card{}", scene.card),
        ],
    )?;
    for (key, value) in [
        ("ID_PATH=", scene.path.as_str()),
        ("ID_BUS=", "usb"),
        ("ID_VENDOR_ID=", "1235"),
        ("ID_MODEL_ID=", "8211"),
        ("ID_USB_DRIVER=", "snd-usb-audio"),
    ] {
        if single_field(&properties, key)? != value {
            return None;
        }
    }
    single_field(&properties, "USEC_INITIALIZED=")?
        .parse::<u64>()
        .ok()
        .filter(|age| *age != 0)
}

fn mixer(card: u32, name: &str, kind: &str) -> Option<String> {
    let text = read_tool(
        "amixer",
        &[
            "-D",
            &format!("hw:{card}"),
            "cget",
            &format!("iface=MIXER,name={name}"),
        ],
    )?;
    let (id, label) = text.lines().next()?.split_once(",iface=MIXER,name=")?;
    let _: u32 = id.strip_prefix("numid=")?.parse().ok()?;
    let mut fields = single_field(&text, "; type=")?.split(',');
    if label != format!("'{name}'")
        || fields.next()? != kind
        || !fields.next()?.starts_with("access=r")
        || fields.next()? != "values=1"
    {
        return None;
    }
    Some(text)
}

fn inst(text: &str) -> Option<bool> {
    let index = single_field(text, ": values=")?.parse::<u32>().ok()?;
    match single_field(text, &format!("; Item #{index} "))? {
        "'Inst'" => Some(true),
        "'Line'" => Some(false),
        _ => None,
    }
}

fn direct_monitor(text: &str) -> Option<bool> {
    match single_field(text, ": values=")? {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    }
}

// pw-top prints a driver followed by its indented '+' or '=' followers.
// Only its last sample counts. Follower QUANT/RATE are requests, not readback.
fn clock(text: &str, driver: &Node, ardour: &Node) -> Option<(u32, u32)> {
    let mut group = None;
    let mut observed = None;
    for line in text.lines() {
        let fields: Vec<_> = line.split_whitespace().collect();
        if fields.starts_with(&["S", "ID", "QUANT", "RATE"]) {
            group = None;
            observed = None;
            continue;
        }
        let Some(columns) = fields.get(9..) else {
            continue;
        };
        let id = fields[1].parse::<u64>().ok()?;
        if columns.contains(&"+") || columns.contains(&"=") {
            if fields[0] == "R" && id == ardour.id && columns.last() == Some(&ardour.name.as_str())
            {
                observed = group;
            }
        } else {
            group = if fields[0] == "R"
                && id == driver.id
                && columns.last() == Some(&driver.name.as_str())
            {
                Some((fields[3].parse().ok()?, fields[2].parse().ok()?))
            } else {
                None
            };
        }
    }
    observed.filter(|&(rate, quantum)| rate != 0 && quantum != 0)
}

#[derive(Clone, Copy)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
struct Readings {
    inst: Option<bool>,
    monitor: Option<bool>,
    clock: Option<(u32, u32)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Comparison {
    Incomplete,
    Matches,
    Differs,
}

impl Readings {
    fn comparison(self, routes: [Route; 3]) -> Comparison {
        if self.inst.is_none()
            || self.monitor.is_none()
            || self.clock.is_none()
            || routes.contains(&Route::Unknown)
        {
            Comparison::Incomplete
        } else if self.inst == Some(true)
            && self.monitor == Some(false)
            && self.clock == Some((LIVE_GRAPH.rate, LIVE_GRAPH.quantum))
            && routes == [Route::ExpectedOnly; 3]
        {
            Comparison::Matches
        } else {
            Comparison::Differs
        }
    }
}

fn sample() -> Result<(Scene, Readings), &'static str> {
    let scene = read_scene().ok_or("no unique stock Solo in PipeWire")?;
    let generation = attachment(&scene).ok_or("ALSA card identity unavailable")?;
    let readings = Readings {
        inst: mixer(scene.card, "Line In 2 Level Capture Enum", "ENUMERATED")
            .and_then(|m| inst(&m)),
        monitor: mixer(scene.card, "Direct Monitor Playback Switch", "BOOLEAN")
            .and_then(|m| direct_monitor(&m)),
        clock: scene
            .driver
            .as_ref()
            .zip(scene.ardour.as_ref())
            .and_then(|(d, a)| clock(&read_tool("pw-top", &["-b", "-n", "2"])?, d, a)),
    };
    if attachment(&scene) != Some(generation) || read_scene().as_ref() != Some(&scene) {
        return Err("attachment or observed graph changed while sampling");
    }
    Ok((scene, readings))
}

pub(super) fn run() -> ExitCode {
    let (scene, readings) = match sample() {
        Ok(sample) => sample,
        Err(reason) => {
            eprintln!("stock status unavailable: {reason}");
            return ExitCode::FAILURE;
        }
    };
    println!(
        "stock-solo=1235:8211 card={} scope=controls-clock-direct-links",
        scene.card
    );
    println!(
        "inst={} direct-monitor={}",
        on_off(readings.inst),
        on_off(readings.monitor)
    );
    if let Some((rate, quantum)) = readings.clock {
        println!("rate={rate} quantum={quantum}");
    } else {
        println!("rate=unknown quantum=unknown");
    }
    println!(
        "split-input={} di-input={} monitor-input={}",
        scene.split, scene.di, scene.monitor
    );
    let comparison = readings.comparison([scene.split, scene.di, scene.monitor]);
    let label = match comparison {
        Comparison::Matches => "matches-reference",
        Comparison::Differs => "differs-from-reference",
        Comparison::Incomplete => "incomplete",
    };
    println!("observation={label}");
    if comparison == Comparison::Matches {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    #[kani::unwind(5)]
    fn matching_reference_requires_known_controls_clock_and_three_exclusive_inputs() {
        let readings: Readings = kani::any();
        let routes: [Route; 3] = kani::any();
        let actual = readings.comparison(routes);
        let expected = matches!(
            (readings.inst, readings.monitor, readings.clock, routes),
            (
                Some(true),
                Some(false),
                Some((48_000, 128)),
                [
                    Route::ExpectedOnly,
                    Route::ExpectedOnly,
                    Route::ExpectedOnly
                ]
            )
        );
        assert_eq!(actual == Comparison::Matches, expected);
        kani::cover!(expected);
        kani::cover!(readings.clock == Some((48_000, 128)) && actual == Comparison::Incomplete);
    }
}

//! Resolve the reference session's public `PipeWire` objects in a single dump.
use serde_json::Value;
use std::fmt;

fn unique<T>(mut values: impl Iterator<Item = T>) -> Option<T> {
    let first = values.next()?;
    values.next().is_none().then_some(first)
}

fn props(object: &Value) -> &Value {
    &object["info"]["props"]
}

fn objects<'a>(dump: &'a [Value], kind: &'a str) -> impl Iterator<Item = &'a Value> {
    dump.iter().filter(move |o| o["type"] == kind)
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Node {
    pub id: u64,
    pub name: String,
    serial: u64,
}

impl Node {
    fn read(value: &Value) -> Option<Self> {
        Some(Self {
            id: value["id"].as_u64()?,
            name: props(value)["node.name"].as_str()?.to_owned(),
            serial: props(value)["object.serial"].as_u64()?,
        })
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
#[cfg_attr(kani, derive(kani::Arbitrary))]
pub(super) enum Route {
    ExpectedOnly,
    OtherSource,
    Missing,
    Unknown,
}

impl Route {
    fn add_active(self, observed: (u64, u64), expected: (u64, u64)) -> Self {
        if observed != expected || self == Self::OtherSource {
            Self::OtherSource
        } else if self == Self::Missing {
            Self::ExpectedOnly
        } else {
            Self::Unknown
        }
    }
}

impl fmt::Display for Route {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::ExpectedOnly => "expected-only",
            Self::OtherSource => "other-source",
            Self::Missing => "missing",
            Self::Unknown => "unknown",
        })
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Scene {
    cookie: u64,
    device_serial: u64,
    pub card: u32,
    pub path: String,
    pub driver: Option<Node>,
    pub ardour: Option<Node>,
    pub split: Route,
    pub di: Route,
    pub monitor: Route,
}

const NODE: &str = "PipeWire:Interface:Node";
const PORT: &str = "PipeWire:Interface:Port";

// Require the unique port, not merely a matching display name. A stereo or
// otherwise changed input layout cannot establish the reference mono route.
fn port(dump: &[Value], node: u64, direction: &str, prefix: &str, name: &str) -> Option<u64> {
    let candidate = unique(objects(dump, PORT).filter(|o| {
        props(o)["node.id"] == node
            && o["info"]["direction"] == direction
            && props(o)["port.name"]
                .as_str()
                .is_some_and(|s| s.starts_with(prefix))
    }))?;
    (props(candidate)["port.name"] == name).then(|| candidate["id"].as_u64())?
}

fn incoming(
    dump: &[Value],
    input_node: Option<u64>,
    input_port: Option<u64>,
    source_node: Option<u64>,
    source_port: Option<u64>,
) -> Route {
    let (Some(input), Some(destination), Some(source), Some(expected)) =
        (input_node, input_port, source_node, source_port)
    else {
        return Route::Unknown;
    };
    let mut route = Route::Missing;
    for link in objects(dump, "PipeWire:Interface:Link").map(|o| &o["info"]) {
        if link["input-port-id"].as_u64().is_none() {
            return Route::Unknown;
        }
        if link["input-port-id"] != destination {
            continue;
        }
        match link["state"].as_str() {
            Some("paused" | "init" | "unlinked") => continue,
            Some("active") if link["input-node-id"] == input => (),
            _ => return Route::Unknown,
        }
        let (Some(node), Some(port)) = (
            link["output-node-id"].as_u64(),
            link["output-port-id"].as_u64(),
        ) else {
            return Route::Unknown;
        };
        route = route.add_active((node, port), (source, expected));
    }
    route
}

fn split_input(dump: &[Value], driver: Option<&Node>, source: Option<&Value>) -> Route {
    let (Some(driver), Some(source)) = (driver, source) else {
        return Route::Unknown;
    };
    let Some(group) = props(source)["node.link-group"]
        .as_str()
        .filter(|s| !s.is_empty())
    else {
        return Route::Unknown;
    };
    if props(source)["api.alsa.split.name"] != driver.name {
        return Route::Unknown;
    }
    let split = unique(objects(dump, NODE).filter(|o| {
        let p = props(o);
        p["media.class"] == "Stream/Input/Audio/Internal"
            && p["target.object"] == driver.name
            && p["node.link-group"] == group
    }))
    .and_then(|o| o["id"].as_u64());
    let input = split.and_then(|id| port(dump, id, "input", "input_", "input_AUX1"));
    let output = port(dump, driver.id, "output", "capture_AUX1", "capture_AUX1");
    incoming(dump, split, input, Some(driver.id), output)
}

pub(super) fn scene(dump: &[Value]) -> Option<Scene> {
    let core = unique(objects(dump, "PipeWire:Interface:Core"))?;
    let device = unique(objects(dump, "PipeWire:Interface:Device").filter(|o| {
        let p = props(o);
        p["device.api"] == "alsa"
            && p["device.bus"] == "usb"
            && p["device.vendor.id"] == "0x1235"
            && p["device.product.id"] == "0x8211"
    }))?;
    let p = props(device);
    if p["alsa.driver_name"] != "snd_usb_audio" {
        return None;
    }
    let card = u32::try_from(p["api.alsa.card"].as_u64()?).ok()?;
    let device_id = device["id"].as_u64()?;
    let capture = || {
        objects(dump, NODE).filter(|o| {
            let p = props(o);
            p["device.id"] == device_id
                && p["api.alsa.pcm.card"] == card
                && p["api.alsa.pcm.stream"] == "capture"
        })
    };
    let driver = unique(capture().filter(|o| props(o)["api.alsa.split.parent"] == true))
        .and_then(Node::read);
    let source = unique(capture().filter(|o| {
        props(o)["media.class"] == "Audio/Source" && props(o)["api.alsa.split.position"] == "[AUX1]"
    }));
    let split = split_input(dump, driver.as_ref(), source);
    let ch2 = source.and_then(|o| o["id"].as_u64());
    let ardour = unique(
        objects(dump, NODE)
            .filter(|o| props(o)["node.name"] == "ardour" && props(o)["client.api"] == "jack"),
    )
    .and_then(Node::read);
    let host = ardour.as_ref().map(|n| n.id);
    let ch2_out = ch2.and_then(|id| port(dump, id, "output", "capture_", "capture_MONO"));
    let host_port =
        |direction, prefix, name| host.and_then(|id| port(dump, id, direction, prefix, name));
    let di_in = host_port("input", "Guitar DI/audio_in ", "Guitar DI/audio_in 1");
    let di_out = host_port("output", "Guitar DI/audio_out ", "Guitar DI/audio_out 1");
    let monitor_in = host_port(
        "input",
        "Guitar Monitor/audio_in ",
        "Guitar Monitor/audio_in 1",
    );
    Some(Scene {
        cookie: core["info"]["cookie"].as_u64()?,
        device_serial: p["object.serial"].as_u64()?,
        path: p["device.bus-path"].as_str()?.to_owned(),
        card,
        driver,
        ardour,
        split,
        di: incoming(dump, host, di_in, ch2, ch2_out),
        monitor: incoming(dump, host, monitor_in, host, di_out),
    })
}

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    fn only_a_first_matching_active_link_can_establish_exclusivity() {
        let prior: Route = kani::any();
        let observed: (u64, u64) = kani::any();
        let expected: (u64, u64) = kani::any();
        let after = prior.add_active(observed, expected);
        assert_eq!(
            after == Route::ExpectedOnly,
            prior == Route::Missing && observed.0 == expected.0 && observed.1 == expected.1
        );
        assert!(after != Route::Missing);
        kani::cover!(after == Route::ExpectedOnly);
        kani::cover!(prior == Route::ExpectedOnly && after == Route::OtherSource);
    }
}

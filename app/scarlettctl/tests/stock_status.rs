use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};

const DUMP: &str = include_str!("fixtures/stock-graph.json");
const IDENTITY: &str = "ID_BUS=usb\nID_VENDOR_ID=1235\nID_MODEL_ID=8211\nID_USB_DRIVER=snd-usb-audio\nID_PATH=test-port\nUSEC_INITIALIZED=4438232\n";
const INST: &str = "numid=6,iface=MIXER,name='Line In 2 Level Capture Enum'\n  ; type=ENUMERATED,access=rw------,values=1,items=2\n  ; Item #0 'Line'\n  ; Item #1 'Inst'\n  : values=1\n";
const MONITOR: &str = "numid=10,iface=MIXER,name='Direct Monitor Playback Switch'\n  ; type=BOOLEAN,access=rw------,values=1\n  : values=off\n";
const TOP: &str = "S ID QUANT RATE WAIT BUSY W/Q B/Q ERR FORMAT NAME\nR 65 128 48000 1us 1us 0 0 0 S32LE 2 48000 alsa_input.fake\nR 98 64 0 1us 1us 0 0 0 + ardour\n";
static NEXT: AtomicUsize = AtomicUsize::new(0);

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        let dir = std::env::temp_dir().join(format!(
            "scarlett-stock-{}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&dir).unwrap();
        let f = Self(dir);
        for (name, data) in [
            ("graph", DUMP),
            ("identity", IDENTITY),
            ("inst", INST),
            ("monitor", MONITOR),
            ("top", TOP),
        ] {
            f.write(name, data);
        }
        f.tool("pw-dump", "test \"$#\" -eq 0 || exit 9\n/bin/cat graph");
        f.tool("pw-top", "test \"$*\" = '-b -n 2' || exit 9\n/bin/cat top");
        f.tool("udevadm", "test \"$*\" = 'info -q property -p /sys/class/sound/card3' || exit 9\n/bin/cat identity");
        f.tool(
            "amixer",
            "case \"$*\" in\n\"-D hw:3 cget iface=MIXER,name=Line In 2 Level Capture Enum\") /bin/cat inst;;\n\"-D hw:3 cget iface=MIXER,name=Direct Monitor Playback Switch\") /bin/cat monitor;;\n*) exit 9;;\nesac",
        );
        f
    }

    fn write(&self, name: &str, data: &str) {
        fs::write(self.0.join(name), data).unwrap();
    }

    fn tool(&self, name: &str, script: &str) {
        self.write(name, &format!("#!/bin/sh\n{script}\n"));
        fs::set_permissions(self.0.join(name), fs::Permissions::from_mode(0o700)).unwrap();
    }

    fn run(&self) -> (bool, String) {
        let output = Command::new(env!("CARGO_BIN_EXE_scarlettctl"))
            .arg("status")
            .env("PATH", &self.0)
            .current_dir(&self.0)
            .output()
            .unwrap();
        (
            output.status.success(),
            String::from_utf8(output.stdout).unwrap(),
        )
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[test]
fn observes_only_the_stock_solo_and_its_active_reference_links() {
    let f = Fixture::new();
    let (ok, report) = f.run();
    assert!(
        ok && report.contains("observation=matches-reference"),
        "read back the stock Solo and active guitar links"
    );
    for field in [
        "inst=on",
        "direct-monitor=off",
        "rate=48000 quantum=128",
        "di-input=expected-only",
        "monitor-input=expected-only",
    ] {
        assert!(report.contains(field), "{report}");
    }
    f.write(
        "graph",
        &DUMP.replace(
            "\"output-node-id\":60,\"output-port-id\":75",
            "\"output-node-id\":65,\"output-port-id\":76",
        ),
    );
    let (ok, report) = f.run();
    assert!(!ok && report.contains("di-input=other-source"));
    assert!(!report.contains("matches-reference"));
}

#[test]
fn rejects_unknown_mixer_state_and_uses_only_the_driving_clock() {
    let f = Fixture::new();
    f.write("monitor", &MONITOR.replace("values=off", "values=invalid"));
    f.write("top", &TOP.replace("R 65 128 48000", "R 65 64 48000"));
    let (ok, report) = f.run();
    assert!(!ok && report.contains("direct-monitor=unknown") && report.contains("quantum=64"));
    f.write(
        "top",
        &TOP.replace("48000 alsa_input.fake", "48000 + alsa_input.fake"),
    );
    assert!(f.run().1.contains("rate=unknown quantum=unknown"));
    f.write("monitor", MONITOR);
    f.write("top", TOP);
    f.write(
        "inst",
        &INST.replace("Item #1 'Inst'", "Item #1 'Unexpected'"),
    );
    assert!(f.run().1.contains("inst=unknown"));
}

#[test]
fn rejects_inactive_links_missing_objects_and_attachment_replacement() {
    let f = Fixture::new();
    f.write(
        "graph",
        &DUMP.replace("\"state\":\"active\"", "\"state\":\"paused\""),
    );
    assert!(!f.run().0);
    for graph in [
        "[]",
        "not-json",
        &DUMP.replace("snd_usb_audio", "other_driver"),
    ] {
        f.write("graph", graph);
        assert!(!f.run().0);
    }
    f.write("graph", DUMP);
    f.tool(
        "pw-top",
        "/bin/cat top\n/bin/sed -i 's/4438232/99/' identity",
    );
    let (ok, report) = f.run();
    assert!(!ok && !report.contains("inst=on") && !report.contains("matches-reference"));
}

#[test]
fn follows_the_channel_split_even_when_the_ardour_links_look_correct() {
    let f = Fixture::new();
    f.write(
        "graph",
        &DUMP.replace("\"output-port-id\":86", "\"output-port-id\":76"),
    );
    let (ok, report) = f.run();
    assert!(
        !ok && report.contains("split-input=other-source"),
        "detect Ch 1 wired into the Ch 2 split"
    );
    f.write(
        "graph",
        &DUMP.replace(
            "\"target.object\":\"alsa_input.fake\"",
            "\"target.object\":\"other\"",
        ),
    );
    assert!(f.run().1.contains("split-input=unknown"));
}

#[test]
fn does_not_use_a_foreign_control_or_a_previous_clock_sample() {
    let f = Fixture::new();
    f.write(
        "inst",
        &INST.replace("Line In 2 Level Capture Enum", "Other control"),
    );
    f.write(
        "top",
        &(TOP.to_owned() + "S ID QUANT RATE WAIT BUSY W/Q B/Q ERR FORMAT NAME\n"),
    );
    let (ok, report) = f.run();
    assert!(!ok && report.contains("inst=unknown") && report.contains("quantum=unknown"));
}

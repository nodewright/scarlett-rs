package main

import (
	"path/filepath"
	"strings"
	"testing"
)

const params96 = "access: RW_INTERLEAVED\nformat: S32_LE\nsubformat: STD\nchannels: 2\nrate: 96000 (96000/1)\nperiod_size: 480\nbuffer_size: 1920\n"

func duplexTree(t *testing.T) (sys, asound, device string) {
	t.Helper()
	sys, asound, device = stockTree(t)
	for _, index := range []string{"1", "2"} {
		write(t, filepath.Join(device, port+":1."+index, "bAlternateSetting"), " 1\n")
	}
	for _, pcm := range []string{"pcm0c", "pcm0p"} {
		sub := filepath.Join(asound, "card2", pcm, "sub0")
		write(t, filepath.Join(sub, "status"), "state: RUNNING\nowner_pid   : 12345\n")
		write(t, filepath.Join(sub, "hw_params"), params96)
	}
	return sys, asound, device
}

func TestDuplexReadsEachPCMFormatAndStatus(t *testing.T) {
	for _, pcm := range []string{"pcm0c", "pcm0p"} {
		for _, bad := range []struct{ file, value string }{
			{"status", "closed\n"}, {"status", "state: XRUN\nowner_pid   : 12345\n"},
			{"status", "state: RUNNING_LATE\n"}, {"hw_params", "no setup\n"},
			{"hw_params", strings.Replace(params96, "S32_LE", "S16_LE", 1)},
			{"hw_params", strings.Replace(params96, "channels: 2\n", "", 1)},
			{"hw_params", params96 + "channels: 1\n"},
			{"hw_params", strings.Replace(params96, "(96000/1)", "(48000/1)", 1)},
		} {
			sys, asound, _ := duplexTree(t)
			write(t, filepath.Join(asound, "card2", pcm, "sub0", bad.file), bad.value)
			if _, err := observeStock(sys, asound, port, "96000"); err == nil || strings.Contains(err.Error(), "12345") {
				t.Fatalf("%s/%s: expected rejection without owner details, got %v", pcm, bad.file, err)
			}
		}
	}
}

func TestDuplexRechecksAttachmentAltAndRunningState(t *testing.T) {
	for _, change := range []string{"address", "alt", "capture-stopped", "playback-stopped"} {
		t.Run(change, func(t *testing.T) {
			sys, asound, device := duplexTree(t)
			card := filepath.Join(asound, "card2")
			err := observeDuringRead(t, filepath.Join(card, "pcm0p/sub0/hw_params"), params96, func() error {
				_, err := observeStock(sys, asound, port, "96000")
				return err
			}, func() {
				switch change {
				case "address":
					write(t, filepath.Join(device, "devnum"), "54\n")
					write(t, filepath.Join(card, "usbbus"), "007/054\n")
				case "alt":
					write(t, filepath.Join(device, port+":1.1/bAlternateSetting"), " 0\n")
				case "capture-stopped":
					write(t, filepath.Join(card, "pcm0c/sub0/status"), "closed\n")
				case "playback-stopped":
					write(t, filepath.Join(card, "pcm0p/sub0/status"), "closed\n")
				}
			})
			if err == nil {
				t.Fatal("accepted changed stock state during duplex observation")
			}
		})
	}
}

func TestDuplexModeIsExplicitAndRequiresASoloRate(t *testing.T) {
	if p, rate, ok := stockArgs([]string{port}); !ok || p != port || rate != "" {
		t.Fatal("default stock check must remain idle-only")
	}
	for _, rate := range []string{"44100", "48000", "88200", "96000", "176400", "192000"} {
		if p, got, ok := stockArgs([]string{port, "--duplex-rate", rate}); !ok || p != port || got != rate {
			t.Errorf("rejected supported Solo rate %s", rate)
		}
	}
	for _, args := range [][]string{nil, {port, "48000"}, {port, "--duplex-rate", ""},
		{port, "--duplex-rate", "0"}, {port, "--duplex-rate", "32000"}, {port, "--other", "48000"}} {
		if _, _, ok := stockArgs(args); ok {
			t.Errorf("accepted unexpected arguments %q", args)
		}
	}
}

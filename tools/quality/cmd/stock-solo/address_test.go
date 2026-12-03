package main

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestStockRequiresExactUSBBusAndRoute(t *testing.T) {
	for _, tc := range []struct{ field, value string }{
		{"devpath", "4\n"}, {"busnum", "8\n"}, {"devnum", "0\n"},
		{"devnum", "128\n"}, {"devnum", "053\n"}, {"devnum", "53junk\n"},
		{"usbbus", ""}, {"usbbus", "7/53\n"}, {"usbbus", "007/053\njunk"},
	} {
		sys, asound, device := stockTree(t)
		dir := device
		if tc.field == "usbbus" {
			dir = filepath.Join(asound, "card2")
		}
		write(t, filepath.Join(dir, tc.field), tc.value)
		if _, err := checkStock(sys, asound, port); err == nil {
			t.Errorf("accepted %s=%q", tc.field, tc.value)
		}
	}
}

func TestMissingCardAddressFailsBeforeInspectingPCMs(t *testing.T) {
	sys, asound, _ := stockTree(t)
	for _, name := range []string{"usbbus", "pcm0c/sub0/status"} {
		if err := os.Remove(filepath.Join(asound, "card2", name)); err != nil {
			t.Fatal(err)
		}
	}
	if _, err := checkStock(sys, asound, port); err == nil || !strings.Contains(err.Error(), "usbbus") {
		t.Fatalf("want missing USB address before inspecting PCM status, got %v", err)
	}
}

func TestStockAddressChangesDuringPCMObservation(t *testing.T) {
	for _, transition := range []string{"alsa-shutdown", "sysfs-address", "both-move"} {
		t.Run(transition, func(t *testing.T) {
			sys, asound, device := stockTree(t)
			err := checkDuringCaptureRead(t, sys, asound, func() {
				usbbus := filepath.Join(asound, "card2/usbbus")
				switch transition {
				case "alsa-shutdown":
					write(t, usbbus, "")
				case "sysfs-address":
					write(t, filepath.Join(device, "devnum"), "127\n")
				case "both-move":
					write(t, filepath.Join(device, "devnum"), "127\n")
					write(t, usbbus, "007/127\n")
				}
			})
			if err == nil {
				t.Fatal("accepted an address change during PCM observation")
			}
			// A later observation may legitimately see a newly enumerated address.
			if transition == "both-move" {
				status := filepath.Join(asound, "card2/pcm0c/sub0/status")
				if err := os.Remove(status); err != nil {
					t.Fatal(err)
				}
				write(t, status, "closed\n")
				if next, err := checkStock(sys, asound, port); err != nil || next.address != "007/127" {
					t.Fatalf("expected the newly observed address, got %+v, %v", next, err)
				}
			}
		})
	}
}

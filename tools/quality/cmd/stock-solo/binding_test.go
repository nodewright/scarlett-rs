package main

import (
	"os"
	"path/filepath"
	"testing"
)

func TestStockRejectsInterfaceChangeDuringPCMRead(t *testing.T) {
	for _, index := range []string{"0", "1", "2"} {
		t.Run("driver"+index, func(t *testing.T) {
			sys, asound, device := stockTree(t)
			driver := filepath.Join(device, port+":1."+index, "driver")
			err := checkDuringCaptureRead(t, sys, asound, func() {
				if err := os.Remove(driver); err != nil {
					t.Fatal(err)
				}
				// Same basename, different driver object.
				other := filepath.Join(t.TempDir(), "snd-usb-audio")
				if err := os.Mkdir(other, 0o755); err != nil {
					t.Fatal(err)
				}
				link(t, other, driver)
			})
			if err == nil {
				t.Fatal("accepted a changed interface driver with closed PCMs")
			}
		})
	}
}

func TestStockRejectsConfigurationAndAltChangesDuringPCMRead(t *testing.T) {
	for _, tc := range []struct{ path, value string }{
		{"bConfigurationValue", "2\n"},
		{port + ":1.1/bAlternateSetting", "1\n"},
		{port + ":1.2/bAlternateSetting", "1\n"},
	} {
		t.Run(tc.path, func(t *testing.T) {
			sys, asound, device := stockTree(t)
			err := checkDuringCaptureRead(t, sys, asound, func() {
				write(t, filepath.Join(device, tc.path), tc.value)
			})
			if err == nil {
				t.Fatal("accepted changed streaming configuration with closed PCMs")
			}
		})
	}
}

func TestStockRechecksControlInterfaceCardDuringPCMRead(t *testing.T) {
	sys, asound, device := stockTree(t)
	card := filepath.Join(device, port+":1.0/sound/card2")
	moved := filepath.Join(sys, "devices/old-card")
	class := filepath.Join(sys, "class/sound/card2")
	err := checkDuringCaptureRead(t, sys, asound, func() {
		if err := os.Rename(card, moved); err != nil {
			t.Fatal(err)
		}
		if err := os.Remove(class); err != nil {
			t.Fatal(err)
		}
		// The class and proc names still refer to the same objects as before.
		// Only the card under the pinned Solo interface was replaced.
		link(t, moved, class)
		if err := os.Mkdir(card, 0o755); err != nil {
			t.Fatal(err)
		}
	})
	if err == nil {
		t.Fatal("accepted a different card under the pinned control interface")
	}
}

package main

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestStockRejectsWrongDeviceBeforeLookingUpTheDriver(t *testing.T) {
	sys, asound, device := stockTree(t)
	write(t, filepath.Join(device, "idProduct"), "0000\n")
	if err := os.Remove(filepath.Join(sys, "bus/usb/drivers/snd-usb-audio")); err != nil {
		t.Fatal(err)
	}
	if _, err := checkStock(sys, asound, port); err == nil || !strings.Contains(err.Error(), "idProduct") {
		t.Fatalf("want Solo identity rejection before driver lookup, got %v", err)
	}
}

func TestStockRejectsActiveInterfaceBeforeLookingAtPCMs(t *testing.T) {
	sys, asound, device := stockTree(t)
	write(t, filepath.Join(device, port+":1.1/bAlternateSetting"), "1\n")
	if err := os.Remove(filepath.Join(asound, "card2/pcm0c/sub0/status")); err != nil {
		t.Fatal(err)
	}
	if _, err := checkStock(sys, asound, port); err == nil || !strings.Contains(err.Error(), "bAlternateSetting") {
		t.Fatalf("want active interface rejection before PCM reads, got %v", err)
	}
}

func TestStockDriverRegistrationMustStillNameThePinnedDriver(t *testing.T) {
	sys, asound, device := stockTree(t)
	registry := filepath.Join(sys, "bus/usb/drivers/snd-usb-audio")
	old := filepath.Join(sys, "old-driver")
	err := checkDuringCaptureRead(t, sys, asound, func() {
		if err := os.Rename(registry, old); err != nil {
			t.Fatal(err)
		}
		if err := os.Mkdir(registry, 0o755); err != nil {
			t.Fatal(err)
		}
		// All interfaces still point to the pinned driver, while the
		// registered stock driver name now resolves to another object.
		for _, index := range []string{"0", "1", "2"} {
			binding := filepath.Join(device, port+":1."+index, "driver")
			if err := os.Remove(binding); err != nil {
				t.Fatal(err)
			}
			link(t, old, binding)
		}
	})
	if err == nil {
		t.Fatal("accepted a replaced stock driver registration")
	}
}

func TestStockControlInterfaceMustStillHaveOneCard(t *testing.T) {
	sys, asound, device := stockTree(t)
	err := checkDuringCaptureRead(t, sys, asound, func() {
		if err := os.Mkdir(filepath.Join(device, port+":1.0/sound/card3"), 0o755); err != nil {
			t.Fatal(err)
		}
	})
	if err == nil {
		t.Fatal("accepted an ambiguous control interface card")
	}
}

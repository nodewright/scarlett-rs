package main

import (
	"path/filepath"
	"strings"
	"testing"
)

func TestClosedPCMOnDifferentUSBDeviceCannotQualifyTheNamedSolo(t *testing.T) {
	sys, asound, _ := stockTree(t)
	// All PCMs say closed and card2 exists in both trees, but ALSA reports
	// another address on the same bus.
	write(t, filepath.Join(asound, "card2/usbbus"), "007/054\n")
	_, err := checkStock(sys, asound, port)
	if err == nil {
		t.Fatal("a closed PCM on a different USB device qualified the named Solo")
	}
	if !strings.Contains(err.Error(), "usbbus") {
		t.Fatalf("want the proc USB address mismatch, got %v", err)
	}
}

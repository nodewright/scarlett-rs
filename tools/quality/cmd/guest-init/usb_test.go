package main

import (
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

const controller = "0000:00:01.0"

func put(t *testing.T, path, value string) {
	t.Helper()
	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(path, []byte(value), 0o644); err != nil {
		t.Fatal(err)
	}
}

func emptyBus(t *testing.T) (sys, ports string) {
	t.Helper()
	sys = t.TempDir()
	if err := os.MkdirAll(filepath.Join(sys, "bus/pci/drivers/xhci_hcd", controller), 0o755); err != nil {
		t.Fatal(err)
	}
	for _, root := range []string{"usb1", "usb2"} {
		put(t, filepath.Join(sys, "bus/usb/devices", root, "idVendor"), "1d6b\n")
	}
	ports = filepath.Join(sys, "kernel/debug/usb/xhci", controller, "ports")
	for i := 1; i <= 8; i++ {
		put(t, filepath.Join(ports, fmt.Sprintf("port%02d/portsc", i)), "0x000002a0 Speed=0 Link=RxDetect PP \n")
	}
	return sys, ports
}

func TestGuestRejectsConnectedPortBeforeEnumeration(t *testing.T) {
	sys, ports := emptyBus(t)
	put(t, filepath.Join(ports, "port05/portsc"), "0x000206e1 Speed=1 Link=Polling CCS PP CSC \n")
	if err := requireEmptyUSB(sys); err == nil {
		t.Fatal("two root hubs must not hide a connected port during USB enumeration")
	} else if !strings.Contains(err.Error(), "port05") {
		t.Fatalf("expected the connected port in the diagnostic, got %v", err)
	}
}

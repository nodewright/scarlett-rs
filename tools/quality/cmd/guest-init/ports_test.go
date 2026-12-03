package main

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestEmptyPortObservations(t *testing.T) {
	sys, ports := emptyBus(t)
	reg := filepath.Join(ports, "port08/portsc")
	// CSC records a past change; it is not the current connection status.
	put(t, reg, "0x000202a0 Speed=0 Link=RxDetect PP CSC \n")
	if err := requireEmptyUSB(sys); err != nil {
		t.Fatal(err)
	}
	for _, invalid := range []string{
		"0x00000201 Speed=0\n", "0x00000000 Speed=0\n", "0xffffffff \n",
		"Speed=0 Link=RxDetect PP \n", "0x000002g0 PP \n", "0x200 PP \n", "",
	} {
		put(t, reg, invalid)
		if err := requireEmptyUSB(sys); err == nil || !strings.Contains(err.Error(), "port08") {
			t.Errorf("accepted or misidentified PORTSC %q: %v", invalid, err)
		}
	}
	if err := os.Remove(reg); err != nil {
		t.Fatal(err)
	}
	if err := requireEmptyUSB(sys); err == nil {
		t.Fatal("accepted a port with no status register")
	}
}

func TestRequireCompleteControllerInventory(t *testing.T) {
	sys, ports := emptyBus(t)
	put(t, filepath.Join(ports, "port09/portsc"), "0x00000200 PP \n")
	if err := requireEmptyUSB(sys); err == nil {
		t.Fatal("accepted unexpected ninth port")
	}
	// Eight entries, but port01 is gone and the extra port cannot stand in for it.
	if err := os.Rename(filepath.Join(ports, "port01"), filepath.Join(t.TempDir(), "missing")); err != nil {
		t.Fatal(err)
	}
	if err := requireEmptyUSB(sys); err == nil {
		t.Fatal("ignored a missing port")
	}
}

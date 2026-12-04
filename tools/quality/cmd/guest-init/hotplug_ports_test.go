package main

import (
	"path/filepath"
	"testing"
)

func TestHotplugReportsTheActualMisplacedDevice(t *testing.T) {
	sys, ports := emptyBus(t)
	wantError := func(want string) {
		t.Helper()
		if err := requirePorts(sys, "port05"); err == nil || err.Error() != want {
			t.Fatalf("wrong-connector evidence must distinguish empty from misplaced: got %v, want %s", err, want)
		}
	}
	wantError("port05: expected connected virtual audio device")
	put(t, filepath.Join(ports, "port06/portsc"), "0x00000201 PP CCS \n")
	wantError("port06: connected xHCI port")
}

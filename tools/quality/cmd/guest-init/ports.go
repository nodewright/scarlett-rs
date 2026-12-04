package main

import (
	"fmt"
	"os"
	"path/filepath"
	"strconv"
	"strings"
)

// The pinned QEMU controller has four USB 2 and four USB 3 ports. Linux's
// xhci-debugfs reads each live PORTSC register independently of enumeration.
func requirePorts(sys, connectedPort string) error {
	controllers, err := filepath.Glob(filepath.Join(sys, "bus/pci/drivers/xhci_hcd/0000:*"))
	if err != nil || len(controllers) != 1 {
		return fmt.Errorf("expected one bound virtual xHCI controller: %v", controllers)
	}
	dir := filepath.Join(sys, "kernel/debug/usb/xhci", filepath.Base(controllers[0]), "ports")
	ports, err := os.ReadDir(dir)
	if err != nil {
		return err
	}
	if len(ports) != 8 {
		return fmt.Errorf("expected eight virtual xHCI ports, found %d", len(ports))
	}
	foundConnection := false
	for i, port := range ports {
		name := fmt.Sprintf("port%02d", i+1)
		if port.Name() != name || !port.IsDir() {
			return fmt.Errorf("missing xHCI port directory %s", name)
		}
		data, err := os.ReadFile(filepath.Join(dir, name, "portsc"))
		if err != nil {
			return err
		}
		// xhci_decode_portsc prints "0x%08x " before human-readable flags.
		word, _, ok := strings.Cut(string(data), " ")
		if !ok || len(word) != 10 || !strings.HasPrefix(word, "0x") {
			return fmt.Errorf("%s: malformed PORTSC", name)
		}
		status, err := strconv.ParseUint(word[2:], 16, 32)
		if err != nil || status == 0xffffffff {
			return fmt.Errorf("%s: invalid PORTSC", name)
		}
		const connected, powered = 1 << 0, 1 << 9
		if status&connected != 0 {
			if name != connectedPort {
				return fmt.Errorf("%s: connected xHCI port", name)
			}
			foundConnection = true
		}
		if status&powered == 0 {
			return fmt.Errorf("%s: unpowered xHCI port", name)
		}
	}
	if connectedPort != "" && !foundConnection {
		return fmt.Errorf("%s: expected connected virtual audio device", connectedPort)
	}
	return nil
}

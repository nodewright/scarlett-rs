package main

import (
	"fmt"
	"os"
	"path/filepath"
	"strconv"
	"strings"
)

// device is the pinned sysfs directory. Its bus and physical route must
// match the requested port; devnum belongs to this enumeration only.
func usbAddress(device, port string) (string, error) {
	busText, route, _ := strings.Cut(port, "-") // observeStock validated the port syntax.
	bus, err := strconv.ParseUint(busText, 10, 32)
	if err != nil {
		return "", fmt.Errorf("invalid bus number in %s", port)
	}
	if err := requireLine(filepath.Join(device, "busnum"), busText); err != nil {
		return "", err
	}
	if err := requireLine(filepath.Join(device, "devpath"), route); err != nil {
		return "", err
	}
	raw, err := os.ReadFile(filepath.Join(device, "devnum"))
	if err != nil {
		return "", err
	}
	num, err := strconv.ParseUint(strings.TrimSuffix(string(raw), "\n"), 10, 7)
	if err != nil || num == 0 || string(raw) != strconv.FormatUint(num, 10)+"\n" {
		return "", fmt.Errorf("invalid USB devnum at port %s", port)
	}
	// snd-usb-audio formats the card's usbbus as "%03d/%03d\n".
	return fmt.Sprintf("%03d/%03d", bus, num), nil
}

func checkCardAddressAndPCMs(device, port, procCard string, checkPCMs func(string) error) (string, error) {
	before, err := usbAddress(device, port)
	if err != nil {
		return "", err
	}
	usbbus := filepath.Join(procCard, "usbbus")
	if err := requireLine(usbbus, before); err != nil {
		return "", err
	}
	if err := checkPCMs(procCard); err != nil {
		return "", err
	}
	after, err := usbAddress(device, port)
	if err != nil {
		return "", err
	}
	if after != before {
		return "", fmt.Errorf("USB address changed at port %s", port)
	}
	if err := requireLine(usbbus, before); err != nil {
		return "", err
	}
	return before, nil
}

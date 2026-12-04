package main

import (
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"time"
)

// USB enumeration may still be in progress when PID 1 starts. Only wait for
// the fixed QEMU streaming interface; qualify the whole topology afterwards.
func waitForVirtualAudio() error {
	deadline := time.Now().Add(5 * time.Second)
	for {
		_, err := os.Stat("/sys/bus/usb/devices/1-1:1.1")
		if err == nil || !os.IsNotExist(err) || time.Now().After(deadline) {
			return err
		}
		time.Sleep(20 * time.Millisecond)
	}
}

func requireAttribute(dir, name, want string) error {
	data, err := os.ReadFile(filepath.Join(dir, name))
	if err != nil {
		return err
	}
	if strings.TrimSpace(string(data)) != want {
		return fmt.Errorf("%s/%s: expected %s", dir, name, want)
	}
	return nil
}

func requireVirtualAudio(sys string, bound bool) error {
	if err := requirePorts(sys, "port05"); err != nil {
		return err
	}
	devices := filepath.Join(sys, "bus/usb/devices")
	ids, err := filepath.Glob(filepath.Join(devices, "*/idVendor"))
	if err != nil || len(ids) != 3 {
		return fmt.Errorf("expected only the two root hubs and the virtual audio device")
	}
	// Glob sorts the paths. These are the root hubs and connector used by
	// the pinned machine, not a search for a suitable audio peripheral.
	for i, want := range []string{"1-1", "usb1", "usb2"} {
		if filepath.Base(filepath.Dir(ids[i])) != want {
			return fmt.Errorf("unexpected USB device on the virtual bus")
		}
	}
	for _, field := range []struct{ name, want string }{
		{"idVendor", "46f4"}, {"idProduct", "0002"}, {"speed", "12"},
		{"bConfigurationValue", "1"}, {"bNumInterfaces", "2"},
	} {
		if err := requireAttribute(filepath.Join(devices, "1-1"), field.name, field.want); err != nil {
			return err
		}
	}
	stock := filepath.Join(sys, "bus/usb/drivers/snd-usb-audio")
	for i, subclass := range []string{"01", "02"} {
		intf := filepath.Join(devices, fmt.Sprintf("1-1:1.%d", i))
		for _, field := range []struct{ name, want string }{
			{"bInterfaceNumber", fmt.Sprintf("%02x", i)}, {"bAlternateSetting", "0"},
			{"bInterfaceClass", "01"}, {"bInterfaceSubClass", subclass}, {"bInterfaceProtocol", "00"},
		} {
			if err := requireAttribute(intf, field.name, field.want); err != nil {
				return err
			}
		}
		link := filepath.Join(intf, "driver")
		if bound {
			owner, err := filepath.EvalSymlinks(link)
			if err != nil {
				return err
			}
			if owner != stock {
				return fmt.Errorf("%s: expected stock driver", intf)
			}
		} else if _, err := os.Lstat(link); !os.IsNotExist(err) {
			if err != nil {
				return err
			}
			return fmt.Errorf("%s: expected unbound interface", intf)
		}
	}
	return nil
}

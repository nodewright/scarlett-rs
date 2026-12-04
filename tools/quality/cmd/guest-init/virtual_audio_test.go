package main

import (
	"os"
	"path/filepath"
	"testing"
)

func virtualAudioBus(t *testing.T) (sys, ports string) {
	t.Helper()
	sys, ports = emptyBus(t)
	put(t, filepath.Join(ports, "port05/portsc"), "0x00000201 powered and connected\n")
	devices := filepath.Join(sys, "bus/usb/devices")
	for path, value := range map[string]string{
		"1-1/idVendor": "46f4", "1-1/idProduct": "0002", "1-1/speed": "12",
		"1-1/bConfigurationValue": "1", "1-1/bNumInterfaces": " 2",
		"1-1:1.0/bInterfaceNumber": "00", "1-1:1.0/bAlternateSetting": " 0",
		"1-1:1.0/bInterfaceClass": "01", "1-1:1.0/bInterfaceSubClass": "01", "1-1:1.0/bInterfaceProtocol": "00",
		"1-1:1.1/bInterfaceNumber": "01", "1-1:1.1/bAlternateSetting": " 0",
		"1-1:1.1/bInterfaceClass": "01", "1-1:1.1/bInterfaceSubClass": "02", "1-1:1.1/bInterfaceProtocol": "00",
	} {
		put(t, filepath.Join(devices, path), value+"\n")
	}
	return sys, ports
}

func TestVirtualStockRequiresBothBindingsAndBothReleases(t *testing.T) {
	sys, _ := virtualAudioBus(t)
	drivers := filepath.Join(sys, "bus/usb/drivers")
	for _, owner := range []string{"snd-usb-audio", "other"} {
		if err := os.MkdirAll(filepath.Join(drivers, owner), 0o755); err != nil {
			t.Fatal(err)
		}
	}
	owners := []string{"unbound", "snd-usb-audio", "other", "dangling"}
	for _, control := range owners {
		for _, stream := range owners {
			t.Run(control+"_"+stream, func(t *testing.T) {
				for intf, owner := range map[string]string{"1-1:1.0": control, "1-1:1.1": stream} {
					if owner == "unbound" {
						continue
					}
					link := filepath.Join(sys, "bus/usb/devices", intf, "driver")
					if err := os.Symlink(filepath.Join(drivers, owner), link); err != nil {
						t.Fatal(err)
					}
					t.Cleanup(func() {
						if err := os.Remove(link); err != nil {
							t.Error(err)
						}
					})
				}
				if got := requireVirtualAudio(sys, false) == nil; got != (control == "unbound" && stream == "unbound") {
					t.Error("release requires both driver links to be absent")
				}
				if got := requireVirtualAudio(sys, true) == nil; got != (control == "snd-usb-audio" && stream == "snd-usb-audio") {
					t.Error("binding requires both interfaces to resolve to the stock driver")
				}
			})
		}
	}
}

func TestVirtualStockRejectsUnqualifiedTopology(t *testing.T) {
	for _, tc := range []struct{ path, value string }{
		{"bus/usb/devices/1-1/idVendor", "1235"},
		{"bus/usb/devices/1-1/idProduct", "8211"},
		{"bus/usb/devices/1-1/speed", "480"},
		{"bus/usb/devices/1-1/bConfigurationValue", "2"},
		{"bus/usb/devices/1-1/bNumInterfaces", "3"},
		{"bus/usb/devices/1-1:1.1/bAlternateSetting", "1"},
		{"bus/usb/devices/1-1:1.0/bInterfaceSubClass", "02"},
		{"bus/usb/devices/1-1:1.1/bInterfaceProtocol", "20"},
		{"bus/usb/devices/1-2/idVendor", "1234"},
	} {
		t.Run(tc.path, func(t *testing.T) {
			sys, _ := virtualAudioBus(t)
			put(t, filepath.Join(sys, tc.path), tc.value+"\n")
			if err := requireVirtualAudio(sys, false); err == nil {
				t.Fatal("accepted a different virtual fixture")
			}
		})
	}
	sys, ports := virtualAudioBus(t)
	put(t, filepath.Join(ports, "port06/portsc"), "0x00000201 attached but not enumerated\n")
	if err := requireVirtualAudio(sys, false); err == nil {
		t.Fatal("an extra connected port must be rejected before enumeration")
	}
	put(t, filepath.Join(ports, "port06/portsc"), "0x00000200 disconnected\n")
	put(t, filepath.Join(ports, "port05/portsc"), "0x00000200 disconnected\n")
	if err := requireVirtualAudio(sys, false); err == nil {
		t.Fatal("stale attributes must not hide a disconnected fixture")
	}
}

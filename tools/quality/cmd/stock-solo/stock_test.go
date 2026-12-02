package main

import (
	"os"
	"path/filepath"
	"testing"
)

func TestStockCheckUsesOnlyNamedPortAndItsCard(t *testing.T) {
	sys, asound, _ := stockTree(t)
	// A second attachment and an active PCM elsewhere are outside this check.
	write(t, filepath.Join(sys, "bus/usb/devices/3-1/idVendor"), "1235\n")
	write(t, filepath.Join(asound, "card4/pcm0c/sub0/status"), "state: RUNNING\n")
	card, err := checkStock(sys, asound, port)
	if err != nil || card != "card2" {
		t.Fatalf("stock Solo: got %q, %v", card, err)
	}
	for _, invalid := range []string{"", "usb7", "7-4:1.0", "7-*", "../7-4.1", "7-4.1/../7-4.1", "3-1"} {
		if _, err := checkStock(sys, asound, invalid); err == nil {
			t.Errorf("accepted port %q", invalid)
		}
	}
}

func TestRejectMismatchedUSBAndActiveStreaming(t *testing.T) {
	for path, value := range map[string]string{
		"idVendor": "0000", "idProduct": "0000", "speed": "12", "bConfigurationValue": "2",
		port + ":1.1/bAlternateSetting": "1", port + ":1.2/bAlternateSetting": "1",
	} {
		t.Run(path, func(t *testing.T) {
			sys, asound, device := stockTree(t)
			write(t, filepath.Join(device, path), value)
			if _, err := checkStock(sys, asound, port); err == nil {
				t.Fatalf("accepted unexpected %s", path)
			}
		})
	}
}

func TestStockDriverAndCardIdentity(t *testing.T) {
	for _, path := range []string{
		"devices/" + port + "/" + port + ":1.0/driver",
		"devices/" + port + "/" + port + ":1.1/driver",
		"devices/" + port + "/" + port + ":1.2/driver",
		"class/sound/card2",
	} {
		t.Run(path, func(t *testing.T) {
			sys, asound, _ := stockTree(t)
			name := filepath.Join(sys, path)
			if err := os.Remove(name); err != nil {
				t.Fatal(err)
			}
			if _, err := checkStock(sys, asound, port); err == nil {
				t.Fatal("accepted missing binding")
			}
			other := filepath.Join(t.TempDir(), filepath.Base(name))
			if err := os.Mkdir(other, 0o755); err != nil {
				t.Fatal(err)
			}
			link(t, other, name)
			if _, err := checkStock(sys, asound, port); err == nil {
				t.Fatal("accepted foreign binding")
			}
		})
	}
}

func TestRequireEverySubstreamInBothDirections(t *testing.T) {
	for _, direction := range []string{"p", "c"} {
		t.Run(direction, func(t *testing.T) {
			sys, asound, _ := stockTree(t)
			pcm := filepath.Join(asound, "card2", "pcm0"+direction)
			write(t, filepath.Join(pcm, "sub1/status"), "state: RUNNING\n")
			if _, err := checkStock(sys, asound, port); err == nil {
				t.Fatal("ignored busy second substream")
			}
			if err := os.Rename(pcm, filepath.Join(t.TempDir(), "detached")); err != nil {
				t.Fatal(err)
			}
			if _, err := checkStock(sys, asound, port); err == nil {
				t.Fatal("accepted missing direction")
			}
			if err := os.Mkdir(pcm, 0o755); err != nil {
				t.Fatal(err)
			}
			if _, err := checkStock(sys, asound, port); err == nil {
				t.Fatal("accepted direction with no substreams")
			}
		})
	}
}

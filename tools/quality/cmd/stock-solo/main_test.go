package main

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func write(t *testing.T, path, value string) {
	t.Helper()
	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(path, []byte(value), 0o644); err != nil {
		t.Fatal(err)
	}
}

func link(t *testing.T, target, path string) {
	t.Helper()
	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.Symlink(target, path); err != nil {
		t.Fatal(err)
	}
}

const port = "7-4.1"

func checkStock(sys, asound, port string) (*stockObservation, error) {
	return observeStock(sys, asound, port, "")
}

func stockTree(t *testing.T) (sys, asound, device string) {
	t.Helper()
	root := t.TempDir()
	sys, asound = filepath.Join(root, "sys"), filepath.Join(root, "asound")
	device = filepath.Join(sys, "devices", port)
	link(t, device, filepath.Join(sys, "bus/usb/devices", port))
	for name, value := range map[string]string{
		"idVendor": "1235\n", "idProduct": "8211\n", "speed": "480\n", "bConfigurationValue": "1\n",
		"busnum": "7\n", "devnum": "53\n", "devpath": "4.1\n",
	} {
		write(t, filepath.Join(device, name), value)
	}
	driver := filepath.Join(sys, "bus/usb/drivers/snd-usb-audio")
	if err := os.MkdirAll(driver, 0o755); err != nil {
		t.Fatal(err)
	}
	for _, index := range []string{"0", "1", "2"} {
		intf := filepath.Join(device, port+":1."+index)
		link(t, driver, filepath.Join(intf, "driver"))
		write(t, filepath.Join(intf, "bAlternateSetting"), " 0\n")
	}
	card := filepath.Join(device, port+":1.0", "sound/card2")
	if err := os.MkdirAll(card, 0o755); err != nil {
		t.Fatal(err)
	}
	link(t, card, filepath.Join(sys, "class/sound/card2"))
	write(t, filepath.Join(asound, "card2/usbbus"), "007/053\n")
	for _, pcm := range []string{"pcm0c", "pcm0p"} {
		write(t, filepath.Join(asound, "card2", pcm, "sub0/status"), "closed\n")
	}
	return sys, asound, device
}

func TestOpenCaptureAtIdleAltIsNotStockIdle(t *testing.T) {
	sys, asound, _ := stockTree(t)
	write(t, filepath.Join(asound, "card2/pcm0c/sub0/status"), "state: OPEN\nowner_pid: 12345\n")
	_, err := checkStock(sys, asound, port)
	if err == nil {
		t.Fatal("idle altsetting must not hide an open capture PCM")
	}
	if strings.Contains(err.Error(), "12345") {
		t.Fatalf("diagnostic copied PCM owner data: %v", err)
	}
}

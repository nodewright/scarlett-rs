package main

import (
	"os"
	"path/filepath"
	"syscall"
	"testing"
	"time"
)

func TestStockCheckUsesOnlyNamedPortAndItsCard(t *testing.T) {
	sys, asound, _ := stockTree(t)
	// A second attachment and an active PCM elsewhere are outside this check.
	write(t, filepath.Join(sys, "bus/usb/devices/3-1/idVendor"), "1235\n")
	write(t, filepath.Join(asound, "card4/pcm0c/sub0/status"), "state: RUNNING\n")
	observed, err := checkStock(sys, asound, port)
	if err != nil || observed.card != "card2" || observed.address != "007/053" {
		t.Fatalf("stock Solo: got %+v, %v", observed, err)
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
			targetName := "snd-usb-audio"
			if path == "class/sound/card2" {
				targetName = "card2"
			}
			other := filepath.Join(t.TempDir(), targetName)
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

func TestReplacedProcCardCannotPassDuringObservation(t *testing.T) {
	sys, asound, _ := stockTree(t)
	card := filepath.Join(asound, "card2")
	err := checkDuringCaptureRead(t, sys, asound, func() {
		if err := os.Rename(card, filepath.Join(asound, "old-card")); err != nil {
			t.Fatal(err)
		}
		write(t, filepath.Join(card, "usbbus"), "007/053\n")
		for _, pcm := range []string{"pcm0c", "pcm0p"} {
			write(t, filepath.Join(card, pcm, "sub0/status"), "closed\n")
		}
	})
	if err == nil {
		t.Fatal("accepted a proc card number reused during observation")
	}
}

func checkDuringCaptureRead(t *testing.T, sys, asound string, change func()) error {
	t.Helper()
	status := filepath.Join(asound, "card2/pcm0c/sub0/status")
	return observeDuringRead(t, status, "closed\n", func() error {
		_, err := checkStock(sys, asound, port)
		return err
	}, change)
}

func observeDuringRead(t *testing.T, path, value string, check func() error, change func()) error {
	t.Helper()
	if err := os.Remove(path); err != nil {
		t.Fatal(err)
	}
	if err := syscall.Mkfifo(path, 0o600); err != nil {
		t.Fatal(err)
	}
	// Opening the writer synchronizes with the observer reaching this PCM.
	type writerResult struct {
		file *os.File
		err  error
	}
	writer := make(chan writerResult, 1)
	done := make(chan error, 1)
	go func() {
		f, err := os.OpenFile(path, os.O_WRONLY, 0)
		writer <- writerResult{f, err}
	}()
	go func() {
		done <- check()
	}()
	select {
	case w := <-writer:
		if w.err != nil {
			t.Fatal(w.err)
		}
		defer w.file.Close()
		change()
		if _, err := w.file.WriteString(value); err != nil {
			t.Fatal(err)
		}
		if err := w.file.Close(); err != nil {
			t.Fatal(err)
		}
	case err := <-done:
		t.Fatalf("check returned before reading %s: %v", path, err)
	case <-time.After(5 * time.Second):
		t.Fatalf("check never reached %s", path)
	}
	return <-done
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

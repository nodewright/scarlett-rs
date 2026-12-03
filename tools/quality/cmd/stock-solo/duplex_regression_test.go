package main

import (
	"path/filepath"
	"testing"
)

func TestStockDuplexRequiresTwoRunningPCMsAtTheRequestedRate(t *testing.T) {
	sys, asound, device := stockTree(t)
	if _, err := observeStock(sys, asound, port, "48000"); err == nil {
		t.Fatal("closed stock PCMs qualified as 48 kHz duplex")
	}
	for _, index := range []string{"1", "2"} {
		write(t, filepath.Join(device, port+":1."+index, "bAlternateSetting"), " 1\n")
	}
	for _, pcm := range []string{"pcm0c", "pcm0p"} {
		sub := filepath.Join(asound, "card2", pcm, "sub0")
		write(t, filepath.Join(sub, "status"), "state: RUNNING\nowner_pid   : 12345\n")
		write(t, filepath.Join(sub, "hw_params"), "format: S32_LE\nchannels: 2\nrate: 48000 (48000/1)\n")
	}
	observed, err := observeStock(sys, asound, port, "48000")
	if err != nil || observed.card != "card2" || observed.address != "007/053" {
		t.Fatalf("48 kHz stock duplex: got %+v, %v", observed, err)
	}
	if _, err := observeStock(sys, asound, port, "96000"); err == nil {
		t.Fatal("48 kHz stock clients qualified as 96 kHz duplex")
	}
	write(t, filepath.Join(asound, "card2/pcm0p/sub0/status"), "state: PREPARED\n")
	if _, err := observeStock(sys, asound, port, "48000"); err == nil {
		t.Fatal("capture alone qualified as duplex at two active altsettings")
	}
}

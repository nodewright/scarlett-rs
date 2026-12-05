package guestboot

import (
	"strings"
	"testing"
)

func TestBootDiagnosticHasATokenBoundary(t *testing.T) {
	const ready = "SCARLETT_NO_DEVICE_BOOT_OK"
	for _, line := range []string{"DEBUG: virtual fixture", "DEBUG: previous DEBUG: setup"} {
		if err := Check(strings.NewReader(line+"\n"+ready+"\n"+PowerDown+"\n"), []string{ready}, nil); err != nil {
			t.Fatalf("ordinary DEBUG line refused: %v", err)
		}
	}
	for _, line := range []string{"[1.23] BUG: synthetic", "DEBUG: prelude; BUG: synthetic"} {
		if err := Check(strings.NewReader(line+"\n"+ready+"\n"+PowerDown+"\n"), []string{ready}, nil); err == nil {
			t.Fatalf("missed separate diagnostic in %q", line)
		}
	}
}

func TestGuestBootChecksTheWholeTranscript(t *testing.T) {
	for _, boot := range []struct {
		name     string
		outcomes []string
	}{
		{"empty", []string{"SCARLETT_STOCK_MODULE_ROUNDTRIP_OK", "SCARLETT_NO_DEVICE_BOOT_OK"}},
		{"occupied", []string{"guest check: port05: connected xHCI port"}},
		{"lockdep-disabled", []string{"guest check: before stock load: expected prove_locking to be 1"}},
		{"extra-port", []string{"guest check: port06: connected xHCI port"}},
		{"stock-audio", []string{
			"SCARLETT_STOCK_LOAD cycle=1", "SCARLETT_STOCK_CYCLE cycle=1 bound=2 released=2 modules=0",
			"SCARLETT_STOCK_LOAD cycle=2", "SCARLETT_STOCK_CYCLE cycle=2 bound=2 released=2 modules=0",
			"SCARLETT_VIRTUAL_STOCK_AUDIO_OK",
		}},
	} {
		t.Run(boot.name, func(t *testing.T) {
			markers := strings.Join(boot.outcomes, "\r\n") + "\r\n"
			end := PowerDown + "\r\n"
			if err := Check(strings.NewReader("Linux version\r\n"+markers+end), boot.outcomes, nil); err != nil {
				t.Fatal(err)
			}
			for _, text := range []string{
				"WARNING: synthetic boot diagnostic\r\n" + markers + end,
				markers + "BUG: synthetic boot diagnostic\r\n" + end,
				markers + end + "Kernel panic - synthetic boot diagnostic\r\n",
				markers + "guest check: unexpected refusal\r\n" + end,
				markers + "SCARLETT_UNEXPECTED\r\n" + end,
				end + markers,
				markers + end + end,
				markers,
				end,
			} {
				if err := Check(strings.NewReader(text), boot.outcomes, nil); err == nil {
					t.Errorf("accepted unqualified transcript: %q", text)
				}
			}
		})
	}
}

package main

import (
	"strings"
	"testing"
)

func TestBootDiagnosticHasATokenBoundary(t *testing.T) {
	const ready = "SCARLETT_NO_DEVICE_BOOT_OK"
	for _, line := range []string{"DEBUG: virtual fixture", "DEBUG: previous DEBUG: setup"} {
		if err := checkBoot(strings.NewReader(line+"\n"+ready+"\n"+powerDown+"\n"), []string{ready}); err != nil {
			t.Fatalf("ordinary DEBUG line refused: %v", err)
		}
	}
	for _, line := range []string{"[1.23] BUG: synthetic", "DEBUG: prelude; BUG: synthetic"} {
		if err := checkBoot(strings.NewReader(line+"\n"+ready+"\n"+powerDown+"\n"), []string{ready}); err == nil {
			t.Fatalf("missed separate diagnostic in %q", line)
		}
	}
}

func TestNoDeviceBootChecksTheWholeTranscript(t *testing.T) {
	for _, boot := range []struct {
		name     string
		outcomes []string
	}{
		{"empty", []string{"SCARLETT_STOCK_MODULE_ROUNDTRIP_OK", "SCARLETT_NO_DEVICE_BOOT_OK"}},
		{"occupied", []string{"guest check: port05: connected xHCI port"}},
		{"lockdep-disabled", []string{"guest check: before stock load: expected prove_locking to be 1"}},
	} {
		t.Run(boot.name, func(t *testing.T) {
			markers := strings.Join(boot.outcomes, "\r\n") + "\r\n"
			end := powerDown + "\r\n"
			if err := checkBoot(strings.NewReader("Linux version\r\n"+markers+end), boot.outcomes); err != nil {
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
				if err := checkBoot(strings.NewReader(text), boot.outcomes); err == nil {
					t.Errorf("accepted unqualified transcript: %q", text)
				}
			}
		})
	}
}

package quality

import (
	"strings"
	"testing"
)

func TestReplayRequiresOneNamedTestAndTheIntendedFailure(t *testing.T) {
	const red = "running 1 test\ntest bounds ... FAILED\n\nfailures:\n\n---- bounds stdout ----\nthread 'bounds' panicked at tests/solo.rs:2:5:\npacket outside DMA\n\nfailures:\n    bounds\n\ntest result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 2 filtered out\n"
	const green = "running 1 test\ntest bounds ... ok\n\ntest result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 2 filtered out\n"
	for _, tc := range []struct {
		name, output, marker string
		status               int
		want                 bool
	}{
		{"intended red", red, "packet outside DMA", 101, true},
		{"wrong reason", red, "different assertion", 101, false},
		{"marker only in source path", red, "tests/solo.rs", 101, false},
		{"unexpected process status", red, "packet outside DMA", 1, false},
		{"compile failure", "error: cannot compile bounds: packet outside DMA", "packet outside DMA", 101, false},
		{"intended green", green, "", 0, true},
		{"zero tests", "running 0 tests\ntest result: ok. 0 passed", "", 0, false},
		{"failure on green", red, "", 101, false},
		{"false green", green, "packet outside DMA", 0, false},
	} {
		t.Run(tc.name, func(t *testing.T) {
			if got := replayMatches(tc.output, tc.status, "bounds", tc.marker); got != tc.want {
				t.Fatalf("replayMatches = %t, want %t", got, tc.want)
			}
		})
	}
}

func replayMatches(output string, status int, test, failure string) bool {
	lines := "\n" + output + "\n"
	if !strings.Contains(lines, "\nrunning 1 test\n") {
		return false
	}
	if failure == "" {
		return status == 0 && strings.Contains(lines, "\ntest "+test+" ... ok\n") &&
			strings.Contains(lines, "\ntest result: ok. 1 passed; 0 failed; 0 ignored;")
	}
	_, report, found := strings.Cut(lines, "\n---- "+test+" stdout ----\n")
	panicText, _, ended := strings.Cut(report, "\nfailures:\n")
	_, location, panicked := strings.Cut(panicText, " panicked at ")
	_, message, hasMessage := strings.Cut(location, "\n")
	message, _, _ = strings.Cut(message, "\nnote:")
	return status == 101 && found && ended && panicked && hasMessage && strings.Contains(message, failure) &&
		strings.Contains(lines, "\ntest "+test+" ... FAILED\n") &&
		strings.Contains(lines, "\ntest result: FAILED. 0 passed; 1 failed; 0 ignored;")
}

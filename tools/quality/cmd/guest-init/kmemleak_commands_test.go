package main

import (
	"errors"
	"path/filepath"
	"slices"
	"syscall"
	"testing"
)

type scanRecorder struct {
	commands []string
	failAt   int
}

func (r *scanRecorder) Write(p []byte) (int, error) {
	r.commands = append(r.commands, string(p))
	if len(r.commands) == r.failAt {
		return 0, syscall.EPERM
	}
	return len(p), nil
}

func TestKmemleakRequiresTwoSeparateScanWrites(t *testing.T) {
	path := filepath.Join(t.TempDir(), "report")
	put(t, path, "")
	for _, failAt := range []int{0, 1, 2} {
		r := &scanRecorder{failAt: failAt}
		err := scanAndCheckKmemleak(r, path)
		want := []string{"scan\n", "scan\n"}
		if failAt != 0 {
			want = want[:failAt]
			if !errors.Is(err, syscall.EPERM) {
				t.Fatalf("scan %d refused but got %v", failAt, err)
			}
		} else if err != nil {
			t.Fatalf("two accepted scans and empty report: %v", err)
		}
		if !slices.Equal(r.commands, want) {
			t.Fatalf("failure at %d: writes %q, want %q", failAt, r.commands, want)
		}
	}
	put(t, path, "reported object\n")
	if err := scanAndCheckKmemleak(&scanRecorder{}, path); err == nil {
		t.Fatal("two accepted scan commands do not make a nonempty report clean")
	}
}

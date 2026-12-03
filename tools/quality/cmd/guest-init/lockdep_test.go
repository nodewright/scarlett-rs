package main

import (
	"os"
	"path/filepath"
	"testing"
)

func lockdepProc(t *testing.T, prove, stats string) string {
	t.Helper()
	proc := t.TempDir()
	sysctl := filepath.Join(proc, "sys/kernel")
	if err := os.MkdirAll(sysctl, 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(sysctl, "prove_locking"), []byte(prove), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(proc, "lockdep_stats"), []byte(stats), 0o600); err != nil {
		t.Fatal(err)
	}
	return proc
}

func TestLockdepRejectsDisabledProofChecking(t *testing.T) {
	proc := lockdepProc(t, "0\n", " debug_locks:                             1\n")
	if err := requireLockdep(proc); err == nil {
		t.Fatal("enabled debug locks must not hide disabled dependency checking")
	}
}

func TestLockdepRequiresBothLiveSwitches(t *testing.T) {
	const stats = " lock-classes: 18\n debug_locks:                             1\n\n zapped classes: 0\n"
	for _, tt := range []struct {
		name, prove, stats string
		ok                 bool
	}{
		{"enabled", "1\n", stats, true},
		{"malformed sysctl", "1 0\n", stats, false},
		{"unexpected sysctl value", "2\n", stats, false},
		{"disabled debug locks", "1\n", " debug_locks: 0\n", false},
		{"no debug state", "1\n", " debug_locks_silent: 1\n", false},
		{"malformed debug state", "1\n", " debug_locks: 1 0\n", false},
		{"duplicate debug state", "1\n", stats + " debug_locks: 1\n", false},
	} {
		t.Run(tt.name, func(t *testing.T) {
			proc := lockdepProc(t, tt.prove, tt.stats)
			if err := requireLockdep(proc); (err == nil) != tt.ok {
				t.Fatalf("requireLockdep: %v, want success %t", err, tt.ok)
			}
		})
	}
}

func TestLockdepRequiresReadableProcFiles(t *testing.T) {
	for _, path := range []string{"sys/kernel/prove_locking", "lockdep_stats"} {
		t.Run(path, func(t *testing.T) {
			proc := lockdepProc(t, "1\n", " debug_locks: 1\n")
			if err := os.Remove(filepath.Join(proc, path)); err != nil {
				t.Fatal(err)
			}
			if err := requireLockdep(proc); err == nil {
				t.Fatalf("accepted missing %s", path)
			}
		})
	}
}

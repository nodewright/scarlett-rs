package main

import (
	"errors"
	"os"
	"path/filepath"
	"strings"
)

func requireLockdep(proc string) error {
	prove, err := os.ReadFile(filepath.Join(proc, "sys/kernel/prove_locking"))
	if err != nil {
		return err
	}
	if strings.TrimSpace(string(prove)) != "1" {
		return errors.New("expected prove_locking to be 1")
	}
	stats, err := os.ReadFile(filepath.Join(proc, "lockdep_stats"))
	if err != nil {
		return err
	}
	var found bool
	for line := range strings.SplitSeq(string(stats), "\n") {
		value, ok := strings.CutPrefix(strings.TrimSpace(line), "debug_locks:")
		if !ok {
			continue
		}
		if found || strings.TrimSpace(value) != "1" {
			return errors.New("expected a single enabled debug_locks field")
		}
		found = true
	}
	if !found {
		return errors.New("lockdep_stats missing debug_locks field")
	}
	return nil
}

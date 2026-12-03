package main

import (
	"fmt"
	"io"
	"os"
	"path/filepath"
	"strings"
)

func requireRunning(sub string) error {
	f, err := os.Open(filepath.Join(sub, "status"))
	if err != nil {
		return err
	}
	defer f.Close()
	// Linux prints state first. Bound the read and never log its contents.
	const running = "state: RUNNING\n"
	var prefix [len(running)]byte
	if _, err := io.ReadFull(f, prefix[:]); err != nil || string(prefix[:]) != running {
		return fmt.Errorf("%s: expected RUNNING", sub)
	}
	return nil
}

func checkDuplexParams(sub, rate string) error {
	raw, err := os.ReadFile(filepath.Join(sub, "hw_params"))
	if err != nil {
		return err
	}
	want := map[string]string{
		"format": "S32_LE", "channels": "2", "rate": rate + " (" + rate + "/1)",
	}
	seen := make(map[string]bool)
	for line := range strings.SplitSeq(string(raw), "\n") {
		key, value, _ := strings.Cut(line, ":")
		expected, required := want[key]
		if !required {
			continue
		}
		if seen[key] || value != " "+expected {
			return fmt.Errorf("%s: expected a single %s: %s", sub, key, expected)
		}
		seen[key] = true
	}
	if len(seen) != len(want) {
		return fmt.Errorf("%s: missing stock PCM format, channels or rate", sub)
	}
	return nil
}

func checkDuplexPCMs(card, rate string) error {
	subs := [2]string{filepath.Join(card, "pcm0c/sub0"), filepath.Join(card, "pcm0p/sub0")}
	for _, sub := range subs {
		if err := requireRunning(sub); err != nil {
			return err
		}
	}
	for _, sub := range subs {
		if err := checkDuplexParams(sub, rate); err != nil {
			return err
		}
	}
	for _, sub := range subs {
		if err := requireRunning(sub); err != nil {
			return err
		}
	}
	return nil
}

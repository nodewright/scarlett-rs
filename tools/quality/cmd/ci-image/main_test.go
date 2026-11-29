package main

import (
	"os"
	"path/filepath"
	"testing"
)

func TestOnlyMissingManifestsPermitBuild(t *testing.T) {
	for text, want := range map[string]bool{
		"manifest unknown": true, "manifest unknown: manifest unknown": true,
		"denied: permission_denied: read_package": false, "unauthorized": false,
		"dial tcp: connection refused": false, "503 Service Unavailable": false,
	} {
		if missingManifest(text) != want {
			t.Errorf("unexpected registry decision for %q", text)
		}
	}
}

func TestKeyTracksExactlyBuildContext(t *testing.T) {
	dir := t.TempDir()
	write := func(name, data string) {
		t.Helper()
		if err := os.WriteFile(filepath.Join(dir, name), []byte(data), 0600); err != nil {
			t.Fatal(err)
		}
	}
	write("Dockerfile", "FROM base")
	before, err := contextKey(dir)
	if err != nil {
		t.Fatal(err)
	}
	write("Dockerfile", "FROM patched-base")
	after, err := contextKey(dir)
	if err != nil || after == before {
		t.Fatal("changing a provisioning input must invalidate the key")
	}
}

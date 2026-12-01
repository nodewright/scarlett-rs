package main

import (
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestOnlyMissingManifestsPermitBuild(t *testing.T) {
	for text, want := range map[string]bool{
		"manifest unknown": true, "manifest unknown: manifest unknown": true,
		"denied: permission_denied: read_package": false, "unauthorized": false,
		"dial tcp: connection refused": false, "503 Service Unavailable": false,
	} {
		if missingManifest(text, repository+":expected-key") != want {
			t.Errorf("unexpected registry decision for %q", text)
		}
	}
}

// Exercise the controller with the registry/engine boundary replaced. A cache
// hit must run the digest; a failed pull or second validation must never push.
func TestImageSelection(t *testing.T) {
	const key = "expected-key"
	const tag = repository + ":" + key
	const resolveError = `Error response from daemon: failed to resolve reference "` + tag + `": `
	const missingTag = resolveError + tag + ": not found"
	id := "sha256:" + strings.Repeat("1", 64)
	ref := repository + "@sha256:" + strings.Repeat("2", 64)
	for _, tc := range []struct {
		name, mode, pull, probe, wantRef string
		builds, pushes                   int
	}{
		{"hit", "select", "", "", ref, 0, 0},
		{"registry denied", "publish", "denied", "", "", 0, 0},
		{"verification miss", "select", "manifest unknown", "", "", 0, 0},
		{"verification mismatch", "select", "", "initial", "", 0, 0},
		{"publisher miss", "publish", "manifest unknown", "", ref, 1, 1},
		{"publisher exact tag not found", "publish", missingTag, "", ref, 1, 1},
		{"verification exact tag not found", "select", missingTag, "", "", 0, 0},
		{"different tag not found", "publish", resolveError + repository + ":other: not found", "", "", 0, 0},
		{"different attempted reference", "publish", strings.Replace(missingTag, `"`+tag+`"`, `"`+tag+`-other"`, 1), "", "", 0, 0},
		{"credential not found", "publish", resolveError + "credential helper: not found", "", "", 0, 0},
		{"registry service not found", "publish", "503 Service Unavailable: " + tag + ": not found", "", "", 0, 0},
		{"wrong installed tool", "publish", "", "initial", ref, 1, 1},
		{"bad replacement", "publish", "", "always", "", 1, 0},
	} {
		t.Run(tc.name, func(t *testing.T) {
			dir := t.TempDir()
			t.Setenv("CALLS", filepath.Join(dir, "calls"))
			t.Setenv("PULL_ERROR", tc.pull)
			t.Setenv("PROBE_ERROR", tc.probe)
			script := fmt.Sprintf(`#!/bin/sh
echo "$1" >> "$CALLS"
case "$1" in
pull) if [ -n "$PULL_ERROR" ]; then echo "$PULL_ERROR" >&2; exit 1; fi ;;
image) echo '[{"Id":"%s","Os":"linux","Architecture":"amd64","Config":{"Labels":{"%s":"%s"}},"RepoDigests":["%s"]}]' ;;
run) case "$PROBE_ERROR" in
       always) exit 1 ;;
       initial) grep -qx build "$CALLS" || exit 1 ;;
     esac ;;
esac
`, id, label, key, ref)
			bin := filepath.Join(dir, "engine")
			if err := os.WriteFile(bin, []byte(script), 0700); err != nil {
				t.Fatal(err)
			}
			got, err := engine(bin).selectImage(tc.mode, dir, key)
			if got != tc.wantRef || (err == nil) != (tc.wantRef != "") {
				t.Fatalf("reference %q, error %v", got, err)
			}
			calls, err := os.ReadFile(os.Getenv("CALLS"))
			if err != nil || strings.Count(string(calls), "build\n") != tc.builds || strings.Count(string(calls), "push\n") != tc.pushes {
				t.Fatalf("unexpected calls %s (%v)", calls, err)
			}
		})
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

func TestProductChangesReuseToolchain(t *testing.T) {
	t.Chdir(t.TempDir())
	files := map[string]string{
		"ci/toolchain/Dockerfile": "FROM base", "ci/toolchain/install.sh": "echo install",
		"ci/toolchain/install-extractor.sh": "echo install extractor",
		"ci/toolchain/install-creusot.sh":   "echo install creusot",
		"rust-toolchain.toml":               "rust", "lean-toolchain": "lean",
		"tools/quality/versions.env": "VERSION=1", "tools/quality/go.mod": "module fixture\n\ngo 1.27.4\n",
	}
	for path, data := range files {
		if err := os.MkdirAll(filepath.Dir(path), 0755); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(path, []byte(data), 0644); err != nil {
			t.Fatal(err)
		}
	}
	key := func() string {
		dir := t.TempDir()
		if err := prepare(dir); err != nil {
			t.Fatal(err)
		}
		result, err := contextKey(dir)
		if err != nil {
			t.Fatal(err)
		}
		return result
	}
	before := key()
	if err := os.WriteFile("Cargo.lock", []byte("changed product resolution"), 0644); err != nil {
		t.Fatal(err)
	}
	if key() != before {
		t.Fatal("product lockfile changed image key")
	}
	if err := os.WriteFile("tools/quality/versions.env", []byte("VERSION=2"), 0644); err != nil {
		t.Fatal(err)
	}
	if key() == before {
		t.Fatal("new tool pin reused old image key")
	}
}

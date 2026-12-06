package quality

import (
	"crypto/sha256"
	"encoding/json"
	"io"
	"maps"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"
)

// Cargo lists the actual release artifacts, including executables whose names
// have no extension. Hash only distributable workspace outputs, not .d files,
// host build scripts, third-party packages or intermediate metadata.
func TestReproducibleRelease(t *testing.T) {
	dir := root(t)
	build := func(source string) map[string][sha256.Size]byte {
		t.Helper()
		var meta struct {
			Packages []struct{ ID, Name, Version string }
		}
		if err := json.Unmarshal([]byte(output(t, source, "cargo", "metadata", "--frozen", "--no-deps", "--format-version", "1")), &meta); err != nil {
			t.Fatal(err)
		}
		packages := make(map[string]string)
		for _, pkg := range meta.Packages {
			packages[pkg.ID] = pkg.Name + "@" + pkg.Version
		}
		t.Setenv("CARGO_TARGET_DIR", t.TempDir())
		out := output(t, source, "task", "--silent", "build", "FORMAT=json")
		files := make(map[string][sha256.Size]byte)
		for _, line := range strings.Split(strings.TrimSpace(out), "\n") {
			var item struct {
				Reason     string
				Package    string `json:"package_id"`
				Target     struct{ Kind []string }
				Filenames  []string
				Executable string
			}
			if err := json.Unmarshal([]byte(line), &item); err != nil {
				t.Fatal(err)
			}
			pkg, owned := packages[item.Package]
			if item.Reason != "compiler-artifact" || !owned || slices.Contains(item.Target.Kind, "custom-build") {
				continue
			}
			for _, file := range item.Filenames {
				if file != item.Executable && !slices.Contains([]string{".rlib", ".so", ".a"}, filepath.Ext(file)) {
					continue
				}
				files[pkg+"/"+filepath.Base(file)] = sha256.Sum256(read(t, file))
			}
		}
		if len(files) == 0 {
			t.Fatal("no distributable workspace release artifacts")
		}
		return files
	}
	first, second := build(dir), build(copyCandidate(t, dir))
	if !maps.Equal(first, second) {
		t.Fatal("release artifact names or SHA-256 differ between clean builds")
	}
	for file, digest := range first {
		t.Logf("matching release SHA-256: %x  %s", digest, file)
	}
}

// Include staged, unstaged and new source files, not .git, ignored build
// products or machine-local credentials. Preserve execute bits and symlinks.
func copyCandidate(t *testing.T, dir string) string {
	t.Helper()
	var list strings.Builder
	for _, path := range strings.Split(output(t, dir, "git", "ls-files", "-coz", "--exclude-standard"), "\x00") {
		if path == "" {
			continue
		}
		_, err := os.Lstat(filepath.Join(dir, path))
		if os.IsNotExist(err) {
			continue
		}
		if err != nil {
			t.Fatal(err)
		}
		list.WriteString(path)
		list.WriteByte(0)
	}
	temp := t.TempDir()
	paths := filepath.Join(temp, "paths")
	if err := os.WriteFile(paths, []byte(list.String()), 0o600); err != nil {
		t.Fatal(err)
	}
	archive := filepath.Join(temp, "candidate.tar")
	output(t, dir, "tar", "-cf", archive, "--no-recursion", "--null", "--verbatim-files-from", "-T", paths)
	checkout := t.TempDir()
	output(t, dir, "tar", "-xf", archive, "-C", checkout)
	return checkout
}

func TestRingProof(t *testing.T) {
	requireVerusFunctions(t, "ring",
		"ring::ProducerCursor::plan_write",
		"ring::ConsumerCursor::plan_read",
		"ring::empty_cursors_align",
		"ring::check_snapshot",
		"ring::refresh_cached_observations",
		"ring::check_cached_plans",
		"ring::ProducerCursor::write_frames",
		"ring::copy_span",
		"ring::ConsumerCursor::read_frames",
		"ring::empty_ring_roundtrip",
	)
}

func TestPlaybackPacketProof(t *testing.T) {
	requireVerusFunctions(t, "solo_rate",
		"solo_rate::solo_rate_supported",
		"solo_rate::solo_nominal_q16_16",
		"solo_rate::solo_playback_packet_bytes",
		"solo_rate::synchronous_playback::SoloPlaybackClock::new",
		"solo_rate::synchronous_playback::SoloPlaybackClock::plan_packet",
		"solo_rate::synchronous_playback::check_window_step",
	)
}

func TestMiriMockExchanges(t *testing.T) {
	dir := root(t)
	results := strings.Split(string(read(t, filepath.Join(dir, "target/quality/miri-run.txt"))), "\n")
	// Cargo's successful exit checks failures, but also permits zero tests.
	// Require a known-answer case from each transport suite.
	for _, name := range []string{
		"read_the_matching_complete_table_on_the_resolved_clock",
		"current_rate_comes_from_one_frequency_read",
		"validity_comes_from_one_validity_read",
		"matching_frequency_requires_its_advertised_validity",
		"acknowledged_write_requires_a_fresh_rate_observation",
		"firmware_requires_two_distinct_matched_init_replies",
		"firmware_requires_unframed_read_and_ack_only_startup",
		"observes_only_the_matching_reply_after_out_and_ack",
		"observe_direct_monitor_only_after_upload_activation_and_readback",
		"preserves_neighbors_and_reports_only_the_final_read",
	} {
		if !slices.Contains(results, "test "+name+" ... ok") {
			t.Fatalf("missing passing Miri transport test: %s", name)
		}
	}
}

func requireVerusFunctions(t *testing.T, module string, functions ...string) {
	t.Helper()
	var report struct {
		Results struct {
			Success     bool
			EntireCrate bool `json:"is-verifying-entire-crate"`
			Verified    int
		} `json:"verification-results"`
		Functions map[string]json.RawMessage `json:"func-details"`
	}
	decode(t, filepath.Join(root(t), "target/quality", module+"-verus.json"), &report)
	if !report.Results.Success || !report.Results.EntireCrate || report.Results.Verified < 1 {
		t.Fatal("expected a successful full-crate Verus proof")
	}
	for _, function := range functions {
		if _, ok := report.Functions[function]; !ok {
			t.Fatalf("missing required Verus function %s", function)
		}
		t.Logf("Verus checked %s; %d verified in crate", function, report.Results.Verified)
	}
}

func TestProductionCoverage(t *testing.T) {
	var report struct {
		Data []struct {
			Totals struct {
				Lines struct{ Count, Covered int64 }
			}
			Files []struct{ Filename string }
		}
	}
	dir := root(t)
	decode(t, filepath.Join(dir, "target/quality/coverage.json"), &report)
	if len(report.Data) != 1 {
		t.Fatal("missing or ambiguous LLVM coverage summary")
	}
	data := report.Data[0]
	var excluded map[string]string
	decode(t, filepath.Join(dir, "tools/quality/coverage-exclusions.json"), &excluded)
	measured := make(map[string]bool)
	for _, f := range data.Files {
		path, err := filepath.Rel(dir, f.Filename)
		if err != nil || !filepath.IsLocal(path) || !isProduct(path) || excluded[path] != "" {
			t.Fatalf("non-product file in coverage denominator: %s", f.Filename)
		}
		measured[path] = true
	}
	// A package with no integration target may disappear from LLVM's totals.
	// Missing production files must not silently turn into 100% coverage.
	for _, path := range strings.Split(output(t, dir, "git", "ls-files", "-coz", "--exclude-standard", "--", "*.rs"), "\x00") {
		if _, err := os.Stat(filepath.Join(dir, path)); os.IsNotExist(err) {
			continue // unstaged deletion
		}
		if isProduct(path) && !measured[path] && strings.TrimSpace(excluded[path]) == "" {
			t.Fatalf("product source missing from coverage report: %s", path)
		}
	}
	lines := data.Totals.Lines
	if len(data.Files) == 0 || lines.Count <= 0 || lines.Covered*100 < lines.Count*95 {
		t.Fatalf("production coverage %d/%d lines; require at least 95%%", lines.Covered, lines.Count)
	}
	t.Logf("production coverage: %d/%d lines (%.2f%%)", lines.Covered, lines.Count, 100*float64(lines.Covered)/float64(lines.Count))
}

func TestNoUnknownEvidenceFields(t *testing.T) {
	dir := root(t)
	files, err := filepath.Glob(filepath.Join(dir, "docs/changes/*.json"))
	if err != nil {
		t.Fatal(err)
	}
	for _, file := range files {
		f, err := os.Open(file)
		if err != nil {
			t.Fatal(err)
		}
		d := json.NewDecoder(f)
		d.DisallowUnknownFields()
		var c change
		err = d.Decode(&c)
		if err == nil && d.Decode(new(any)) != io.EOF {
			t.Errorf("%s: trailing data", file)
		}
		if err != nil {
			t.Errorf("%s: %v", file, err)
		}
		if err := f.Close(); err != nil {
			t.Fatal(err)
		}
	}
}

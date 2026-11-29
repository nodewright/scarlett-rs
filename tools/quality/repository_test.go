// Package quality checks repository contracts against the actual checkout.
// Run these acceptance tests uncached: their inputs include Git history and tools.
package quality

import (
	"bytes"
	"encoding/json"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"slices"
	"strings"
	"testing"
)

func output(t *testing.T, dir, program string, args ...string) string {
	t.Helper()
	cmd := exec.Command(program, args...)
	cmd.Dir = dir
	var stderr bytes.Buffer
	cmd.Stderr = &stderr
	data, err := cmd.Output()
	if err != nil {
		t.Fatalf("%s %v in %s: %v\n%s", program, args, dir, err, stderr.String())
	}
	return string(data)
}

func root(t *testing.T) string {
	t.Helper()
	return strings.TrimSpace(output(t, ".", "git", "rev-parse", "--show-toplevel"))
}

func read(t *testing.T, file string) []byte {
	t.Helper()
	data, err := os.ReadFile(file)
	if err != nil {
		t.Fatal(err)
	}
	return data
}

func decode(t *testing.T, file string, dst any) {
	t.Helper()
	if err := json.Unmarshal(read(t, file), dst); err != nil {
		t.Fatalf("%s: %v", file, err)
	}
}

var recordName = regexp.MustCompile(`^(ADR|SPEC)-[0-9]{3}-[a-z0-9-]+\.md$`)

func records(t *testing.T, dir string) map[string]bool {
	t.Helper()
	index := string(read(t, filepath.Join(dir, "README.md")))
	known := make(map[string]bool)
	ids := make(map[string]bool)
	for folder, prefix := range map[string]string{"docs/adrs": "ADR-", "docs/specs": "SPEC-"} {
		entries, err := os.ReadDir(filepath.Join(dir, folder))
		if err != nil {
			t.Fatal(err)
		}
		for _, entry := range entries {
			name := entry.Name()
			if folder == "docs/specs" && name == "phase-1-clarifications.md" {
				continue // accepted addendum to the numbered specifications
			}
			path := folder + "/" + name
			if entry.IsDir() || !recordName.MatchString(name) || !strings.HasPrefix(name, prefix) {
				t.Fatalf("invalid record path: %s", path)
			}
			id := name[:len(prefix)+3]
			title := strings.SplitN(string(read(t, filepath.Join(dir, path))), "\n", 2)[0]
			if ids[id] || !strings.Contains(index, "]("+path+")") ||
				!(strings.HasPrefix(title, "# "+id+" ") || strings.HasPrefix(title, "# "+id+": ")) {
				t.Fatalf("duplicate, unindexed or mistitled record: %s", path)
			}
			ids[id], known[path] = true, true
		}
	}
	return known
}

func proofInventory(t *testing.T, dir string) map[string]bool {
	t.Helper()
	report := string(read(t, filepath.Join(dir, "target/quality/kani-run.txt")))
	found := make(map[string]bool)
	var current string
	for line := range strings.SplitSeq(report, "\n") {
		if name, ok := strings.CutPrefix(line, "Checking harness "); ok {
			current = strings.TrimSuffix(name, "...")
		}
		if line == "VERIFICATION:- SUCCESSFUL" && current != "" {
			found[current] = true
			current = ""
		}
	}
	required := strings.Fields(string(read(t, filepath.Join(dir, "tools/quality/required-kani.txt"))))
	if len(required) == 0 {
		t.Fatal("empty required proof registry")
	}
	for _, name := range required {
		if !found[name] {
			t.Fatalf("required Kani harness not discovered: %s", name)
		}
	}
	for _, path := range strings.Split(output(t, dir, "git", "ls-files", "-coz", "--exclude-standard", "--", "proofs/lean4/*.lean"), "\x00") {
		if path != "" {
			found["lean:"+path] = true
		}
	}
	return found
}

type change struct {
	Kind, Red, Package, Suite, Test, Failure   string
	ADR, Spec, Criterion, Rationale, Empirical string
	Paths, Proofs                              []string
}

var sha = regexp.MustCompile(`^[0-9a-f]{40}$`)
var ident = regexp.MustCompile(`^[A-Za-z0-9_][A-Za-z0-9_-]*$`)
var testName = regexp.MustCompile(`^\w+(::\w+)*$`)
var criterionID = regexp.MustCompile(`^[A-Z][A-Z0-9]*-[0-9]+$`)

func reviewBase(t *testing.T, dir string) string {
	t.Helper()
	base := os.Getenv("QUALITY_BASE")
	if base == strings.Repeat("0", 40) {
		// A branch creation has no "before" commit. Prefer the default branch
		// fork point; on the very first push review from the pre-policy baseline.
		defaultBranch := os.Getenv("QUALITY_DEFAULT_BRANCH")
		if defaultBranch != "" && os.Getenv("GITHUB_REF_NAME") != defaultBranch {
			return strings.TrimSpace(output(t, dir, "git", "merge-base", "refs/remotes/origin/"+defaultBranch, "HEAD"))
		}
		base = "0b3d717e5724825f8d8e60a278204fe9fdd52356"
	}
	if base != "" {
		if !sha.MatchString(base) {
			t.Fatal("QUALITY_BASE must be a full commit SHA")
		}
		return strings.TrimSpace(output(t, dir, "git", "merge-base", base, "HEAD"))
	}
	if os.Getenv("CI") == "true" {
		t.Fatal("CI requires QUALITY_BASE")
	}
	if output(t, dir, "git", "status", "--porcelain") != "" {
		return "HEAD"
	}
	return "HEAD^"
}

func isProduct(path string) bool {
	if !strings.HasSuffix(path, ".rs") {
		return false
	}
	return strings.Contains("/"+path, "/src/") || !strings.Contains("/"+path, "/tests/")
}

func TestRepositoryEvidence(t *testing.T) {
	dir := root(t)
	known, proofs := records(t, dir), proofInventory(t, dir)
	base := reviewBase(t, dir)
	changed := output(t, dir, "git", "diff", "--no-renames", "--name-only", "-z", base, "--") +
		output(t, dir, "git", "ls-files", "--others", "--exclude-standard", "-z")
	added := output(t, dir, "git", "diff", "--no-renames", "--diff-filter=A", "--name-only", "-z", base, "--", "docs/changes") +
		output(t, dir, "git", "ls-files", "--others", "--exclude-standard", "-z", "--", "docs/changes")
	covered := make(map[string]bool)
	for _, file := range strings.Split(added, "\x00") {
		if !strings.HasSuffix(file, ".json") {
			continue
		}
		var c change
		decode(t, filepath.Join(dir, file), &c)
		if !known[c.ADR] || !strings.HasPrefix(c.ADR, "docs/adrs/") ||
			!known[c.Spec] || !strings.HasPrefix(c.Spec, "docs/specs/") || !criterionID.MatchString(c.Criterion) ||
			!regexp.MustCompile(`\b`+regexp.QuoteMeta(c.Criterion)+`\b`).Match(read(t, filepath.Join(dir, c.Spec))) {
			t.Fatalf("%s: unknown ADR, spec or criterion", file)
		}
		if strings.TrimSpace(c.Rationale) == "" || len(c.Paths) == 0 ||
			(len(c.Proofs) == 0 && strings.TrimSpace(c.Empirical) == "") {
			t.Fatalf("%s: explain scope, proof feasibility and affected paths", file)
		}
		for _, name := range c.Proofs {
			if !proofs[name] {
				t.Fatalf("%s: unknown proof %q", file, name)
			}
		}
		for _, path := range c.Paths {
			if !filepath.IsLocal(path) || filepath.Clean(path) != path || !isProduct(path) {
				t.Fatalf("%s: invalid product path %q", file, path)
			}
			covered[path] = true
		}
		replay(t, dir, base, c)
	}
	for _, path := range strings.Split(changed, "\x00") {
		if isProduct(path) && !covered[path] {
			t.Fatalf("%s: missing fresh docs/changes evidence (base %s)", path, base)
		}
	}
}

func replay(t *testing.T, dir, base string, c change) {
	t.Helper()
	if !sha.MatchString(c.Red) || !ident.MatchString(c.Package) || !ident.MatchString(c.Suite) || !testName.MatchString(c.Test) {
		t.Fatal("expected full red SHA, package, integration suite and exact test name")
	}
	if (c.Kind != "behavior" && c.Kind != "characterization") ||
		(c.Kind == "behavior") != (strings.TrimSpace(c.Failure) != "") {
		t.Fatal("only behavior evidence must specify an assertion failure")
	}
	output(t, dir, "git", "merge-base", "--is-ancestor", c.Red, "HEAD")
	if c.Kind == "behavior" {
		output(t, dir, "git", "show", c.Red+":"+c.ADR)
		spec := output(t, dir, "git", "show", c.Red+":"+c.Spec)
		if !regexp.MustCompile(`\b` + regexp.QuoteMeta(c.Criterion) + `\b`).MatchString(spec) {
			t.Fatal("governing criterion must already exist at the red revision")
		}
	}
	if strings.TrimSpace(output(t, dir, "git", "merge-base", base, c.Red)) !=
		strings.TrimSpace(output(t, dir, "git", "rev-parse", base)) {
		// Earlier red revisions remain usable only if the implementation
		// being characterized has not changed between red and review base.
		args := append([]string{"--literal-pathspecs", "diff", "--exit-code", c.Red, base, "--"}, c.Paths...)
		output(t, dir, "git", args...)
	}
	temp := t.TempDir()
	archive := filepath.Join(t.TempDir(), "red.tar")
	output(t, dir, "git", "archive", "--format=tar", "--output="+archive, c.Red)
	output(t, dir, "tar", "-xf", archive, "-C", temp)
	output(t, temp, "cargo", "fetch", "--locked")
	greenSource := suiteSource(t, dir, c.Package, c.Suite)
	redSource := suiteSource(t, temp, c.Package, c.Suite)
	if greenSource != redSource || !bytes.Equal(read(t, filepath.Join(dir, greenSource)), read(t, filepath.Join(temp, redSource))) {
		t.Fatal("the integration test source differs between red and green")
	}
	for _, run := range []struct{ dir, failure string }{{temp, c.Failure}, {dir, ""}} {
		cmd := exec.Command("cargo", "test", "--frozen", "--all-features", "-p", c.Package, "--test", c.Suite, "--", c.Test, "--exact")
		cmd.Dir = run.dir
		cmd.Env = append(os.Environ(), "CARGO_TERM_COLOR=never", "CARGO_TARGET_DIR="+filepath.Join(t.TempDir(), "build"))
		out, err := cmd.CombinedOutput()
		if cmd.ProcessState == nil || !replayMatches(string(out), cmd.ProcessState.ExitCode(), c.Test, run.failure) {
			t.Fatalf("%s replay %s: unexpected test outcome (%v)\n%s", c.Kind, c.Test, err, out)
		}
		t.Logf("%s: %s (%v)", c.Kind, strings.Join(cmd.Args, " "), err)
	}
}

func suiteSource(t *testing.T, dir, pkgName, suite string) string {
	t.Helper()
	var meta struct {
		Packages []struct {
			Name    string
			Targets []struct {
				Name   string
				Kind   []string
				Source string `json:"src_path"`
			}
		}
	}
	if err := json.Unmarshal([]byte(output(t, dir, "cargo", "metadata", "--frozen", "--no-deps", "--format-version", "1")), &meta); err != nil {
		t.Fatal(err)
	}
	for _, pkg := range meta.Packages {
		for _, target := range pkg.Targets {
			if pkg.Name == pkgName && target.Name == suite && slices.Contains(target.Kind, "test") {
				relative, err := filepath.Rel(dir, target.Source)
				if err != nil || !filepath.IsLocal(relative) {
					t.Fatal("integration suite must be inside the checkout")
				}
				return relative
			}
		}
	}
	t.Fatalf("unknown integration suite %s/%s", pkgName, suite)
	return ""
}

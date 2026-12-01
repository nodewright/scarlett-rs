// ci-image prepares one pinned verification environment. It never logs in:
// registry credentials belong to the calling job, outside the container.
package main

import (
	"crypto/sha256"
	"encoding/json"
	"errors"
	"fmt"
	"log"
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"strings"
	"time"
)

const repository = "ghcr.io/epicblackwolfz/scarlett-rs-ci"
const platform = "linux/amd64"
const label = "org.scarlett-rs.toolchain-key"

// Only these files are sent to the builder. The Go language version, not
// the module's dependency graph, is also a provisioning input.
func prepare(dir string) error {
	for _, file := range []string{"ci/toolchain/Dockerfile", "ci/toolchain/install.sh", "ci/toolchain/install-extractor.sh", "ci/toolchain/install-creusot.sh", "tools/quality/versions.env", "rust-toolchain.toml", "lean-toolchain"} {
		data, err := os.ReadFile(file)
		if err != nil {
			return err
		}
		if err := os.WriteFile(filepath.Join(dir, filepath.Base(file)), data, 0644); err != nil {
			return err
		}
	}
	mod, err := os.ReadFile("tools/quality/go.mod")
	if err != nil {
		return err
	}
	version := regexp.MustCompile(`(?m)^go ([0-9]+\.[0-9]+\.[0-9]+)$`).FindSubmatch(mod)
	if version == nil {
		return errors.New("expected an exact stable Go version in tools/quality/go.mod")
	}
	return os.WriteFile(filepath.Join(dir, "go-version"), version[1], 0644)
}

func contextKey(dir string) (string, error) {
	files, err := os.ReadDir(dir) // sorted by name
	if err != nil {
		return "", err
	}
	hash := sha256.New()
	fmt.Fprintln(hash, platform)
	for _, file := range files {
		data, err := os.ReadFile(filepath.Join(dir, file.Name()))
		if err != nil {
			return "", err
		}
		fmt.Fprintf(hash, "%s\x00%d\x00", file.Name(), len(data))
		hash.Write(data)
	}
	return fmt.Sprintf("%x", hash.Sum(nil)), nil
}

func missingManifest(message, tag string) bool {
	message = strings.TrimSpace(message)
	// A generic "not found" can refer to credentials, a service or another
	// resource. Docker's missing-tag diagnostic names the requested tag twice.
	if message == fmt.Sprintf("Error response from daemon: failed to resolve reference %q: %s: not found", tag, tag) {
		return true
	}
	message = strings.ToLower(message)
	return strings.HasSuffix(message, "manifest unknown") || strings.HasSuffix(message, ": name unknown")
}

func incompatiblePlatform(message string) bool {
	return strings.Contains(message, "no matching manifest for "+platform+" in the manifest list entries")
}

type engine string

func (e engine) capture(args ...string) (string, error) {
	b, err := exec.Command(string(e), args...).CombinedOutput()
	return strings.TrimSpace(string(b)), err
}

func (e engine) run(args ...string) error {
	cmd := exec.Command(string(e), args...)
	// stdout of the controller is reserved for the selected immutable reference.
	cmd.Stdout, cmd.Stderr = os.Stderr, os.Stderr
	return cmd.Run()
}

func (e engine) task(ref, target string) error {
	if os.Getuid() == 0 {
		return errors.New("run verification as an unprivileged user")
	}
	root, err := os.Getwd()
	if err != nil {
		return err
	}
	mount := root + ":/workspace"
	if target == "versions" {
		mount += ":ro"
	}
	args := []string{"run", "--rm", "--cap-drop=ALL", "--security-opt=no-new-privileges",
		"--user", fmt.Sprintf("%d:%d", os.Getuid(), os.Getgid()), "-w", "/workspace", "-v", mount,
		"-e", "HOME=/tmp", "-e", "CARGO_HOME=/tmp/cargo", "-e", "GOPATH=/tmp/go",
		"-e", "CI", "-e", "GITHUB_REF_NAME", "-e", "QUALITY_BASE", "-e", "QUALITY_DEFAULT_BRANCH"}
	if e == "podman" {
		args = append(args, "--userns=keep-id", "--security-opt=label=disable")
	}
	args = append(args, ref, "task", target)
	if target == "versions" {
		args = append(args, "lint-container")
	}
	return e.run(args...)
}

var digest = regexp.MustCompile(`^sha256:[0-9a-f]{64}$`)

type image struct {
	ID, Architecture, Os string
	Config               struct{ Labels map[string]string }
	RepoDigests          []string
	Size                 int64
}

func (e engine) inspect(ref string) (image, error) {
	var images []image
	b, err := e.capture("image", "inspect", ref)
	if err != nil {
		return image{}, fmt.Errorf("inspect %s: %w: %s", ref, err, b)
	}
	if err := json.Unmarshal([]byte(b), &images); err != nil || len(images) != 1 {
		return image{}, fmt.Errorf("invalid image inspection for %s", ref)
	}
	return images[0], nil
}

func (i image) registryRef() (string, error) {
	for _, ref := range i.RepoDigests {
		if d, ok := strings.CutPrefix(ref, repository+"@"); ok && digest.MatchString(d) {
			return ref, nil
		}
	}
	return "", errors.New("registry did not supply a digest for " + repository)
}

func (e engine) validate(i image, ref, key string) error {
	if i.Os+"/"+i.Architecture != platform || i.Config.Labels[label] != key {
		return fmt.Errorf("expected %s key %s; found %s/%s key %q", platform, key, i.Os, i.Architecture, i.Config.Labels[label])
	}
	log.Printf("Checking %s (%d bytes)", ref, i.Size)
	return e.task(ref, "versions")
}

// selectImage returns a local content ID on an unpublished build and a
// repository digest on a hit/publication. Product failures never enter here.
func (e engine) selectImage(mode, dir, key string) (string, error) {
	tag := repository + ":" + key
	if mode != "local" && mode != "seed" {
		message, err := e.capture("pull", "--platform", platform, tag)
		switch {
		case err == nil:
			i, err := e.inspect(tag)
			if err != nil {
				return "", err
			}
			ref, err := i.registryRef()
			if err != nil {
				return "", err
			}
			if err := e.validate(i, ref, key); err == nil {
				return ref, nil
			} else if mode == "select" {
				return "", fmt.Errorf("published toolchain %s failed validation: %w", ref, err)
			} else {
				log.Printf("Installed image mismatch: %v; rebuilding once", err)
			}
		case missingManifest(message, tag), incompatiblePlatform(message):
			if mode == "select" {
				return "", fmt.Errorf("no published %s image for %s; the main publisher must provision it", platform, tag)
			}
			log.Printf("Registry has no %s image for key %s", platform, key)
		default:
			return "", fmt.Errorf("pull %s: %w: %s", tag, err, message)
		}
	}
	if err := e.run("build", "--platform", platform, "--label", label+"="+key, "-t", tag, dir); err != nil {
		return "", err
	}
	i, err := e.inspect(tag)
	if err != nil {
		return "", err
	}
	id := "sha256:" + strings.TrimPrefix(i.ID, "sha256:")
	if !digest.MatchString(id) {
		return "", fmt.Errorf("unexpected local image ID %q", i.ID)
	}
	if err := e.validate(i, id, key); err != nil {
		return "", fmt.Errorf("replacement image failed validation: %w", err)
	}
	if mode != "publish" && mode != "seed" {
		return id, nil
	}
	if err := e.run("push", tag); err != nil {
		return "", err
	}
	i, err = e.inspect(tag)
	if err != nil {
		return "", err
	}
	return i.registryRef()
}

func run(args []string) error {
	if len(args) == 0 {
		return errors.New("expected key, local, select, publish, seed or verify REF")
	}
	root, err := exec.Command("git", "rev-parse", "--show-toplevel").Output()
	if err != nil {
		return err
	}
	if err := os.Chdir(strings.TrimSpace(string(root))); err != nil {
		return err
	}
	e := engine(os.Getenv("CONTAINER_ENGINE"))
	if e == "" {
		e = "docker"
	}
	dir, err := os.MkdirTemp("", "scarlett-ci-context-")
	if err != nil {
		return err
	}
	defer os.RemoveAll(dir)
	if err := prepare(dir); err != nil {
		return err
	}
	key, err := contextKey(dir)
	if err != nil {
		return err
	}
	switch args[0] {
	case "key":
		fmt.Println(key)
	case "verify":
		// Recheck identity in the consuming job, even for a publisher output.
		if len(args) != 2 || !digest.MatchString(strings.TrimPrefix(args[1], repository+"@")) {
			return errors.New("verify requires an immutable local ID or registry digest")
		}
		i, err := e.inspect(args[1])
		if err != nil {
			return err
		}
		if i.Os+"/"+i.Architecture != platform || i.Config.Labels[label] != key {
			return fmt.Errorf("image %s does not match %s and key %s", args[1], platform, key)
		}
		return e.task(args[1], "verify")
	case "local", "select", "publish", "seed":
		start := time.Now()
		ref, err := e.selectImage(args[0], dir, key)
		if err != nil {
			return err
		}
		log.Printf("Image ready in %s", time.Since(start).Round(time.Second))
		fmt.Println(ref)
	default:
		return fmt.Errorf("unknown command %q", args[0])
	}
	return nil
}

func main() {
	if err := run(os.Args[1:]); err != nil {
		log.Fatal(err)
	}
}

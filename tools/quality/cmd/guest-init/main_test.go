package main

import (
	"crypto/sha256"
	"fmt"
	"strings"
	"testing"
)

func TestGuestRejectsUninstrumentedConfigEvenWithMatchingDigest(t *testing.T) {
	config := []byte("CONFIG_RUST=y\n# CONFIG_KASAN is not set\n")
	err := verifyConfig(config, fmt.Sprintf("%x", sha256.Sum256(config)))
	if err == nil || !strings.Contains(err.Error(), "CONFIG_KASAN=y") {
		t.Fatalf("require actual KASAN in the booted config, got %v", err)
	}
}

func TestGuestRequiresThePinnedConfigAndExactAssignments(t *testing.T) {
	config := []byte(strings.Join(required, "\n") + "\n")
	digest := fmt.Sprintf("%x", sha256.Sum256(config))
	if err := verifyConfig(config, digest); err != nil {
		t.Fatal(err)
	}
	changed := append(append([]byte(nil), config...), []byte("# another build\n")...)
	if err := verifyConfig(changed, digest); err == nil {
		t.Fatal("accepted a different config with the same required options")
	}
	bad := []byte(strings.Replace(string(config), "CONFIG_KASAN=y", "CONFIG_KASAN=yes", 1))
	if err := verifyConfig(bad, fmt.Sprintf("%x", sha256.Sum256(bad))); err == nil {
		t.Fatal("accepted a prefix instead of an exact assignment")
	}
}

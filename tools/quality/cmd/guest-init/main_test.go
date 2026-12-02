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

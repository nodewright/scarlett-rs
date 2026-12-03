package main

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
)

func TestKmemleakRejectsAReportedObject(t *testing.T) {
	path := filepath.Join(t.TempDir(), "kmemleak")
	const private = "synthetic report contents"
	put(t, path, "unreferenced object: "+private+"\n")
	err := checkKmemleakReport(path)
	if err == nil {
		t.Fatal("an existing kmemleak file must not hide a reported object")
	}
	if strings.Contains(err.Error(), private) {
		t.Fatal("the diagnostic disclosed the report")
	}
}

func TestKmemleakRequiresAnEmptyReadableReport(t *testing.T) {
	path := filepath.Join(t.TempDir(), "kmemleak")
	if err := checkKmemleakReport(path); err == nil {
		t.Fatal("accepted a missing report")
	}
	put(t, path, "")
	if err := checkKmemleakReport(path); err != nil {
		t.Fatalf("empty report: %v", err)
	}
	if err := os.Remove(path); err != nil {
		t.Fatal(err)
	}
	if err := os.Mkdir(path, 0o700); err != nil {
		t.Fatal(err)
	}
	if err := checkKmemleakReport(path); err == nil {
		t.Fatal("accepted a read error as an empty report")
	}
}

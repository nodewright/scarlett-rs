package main

import (
	"os"
	"path/filepath"
)

func requireVirtualAudio(sys string, bound bool) error {
	_, err := os.Stat(filepath.Join(sys, "bus/usb/devices/1-1"))
	return err
}

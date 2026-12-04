package main

import (
	"errors"
	"net"
	"strings"
	"testing"
)

func TestHotplugRejectsSuccessWithoutBinding(t *testing.T) {
	serial := strings.NewReader("SCARLETT_VIRTUAL_HOTPLUG_OK\r\nreboot: Power down\r\n")
	err := compare(serial, "1", func() (net.Conn, error) {
		t.Error("attempted to add a device before the empty guest was ready")
		return nil, errors.New("unexpected monitor connection")
	})
	if err == nil {
		t.Fatal("accepted success and power-down without a stock hotplug observation")
	}
}

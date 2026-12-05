package main

import (
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"maps"
	"net"
	"strings"
	"testing"
)

type exchange struct {
	name  string
	args  map[string]string
	reply string
}

func simulate(conn net.Conn, script []exchange) error {
	defer conn.Close()
	if _, err := fmt.Fprintln(conn, `{"QMP":{"capabilities":[]}}`); err != nil {
		return err
	}
	reader := json.NewDecoder(conn)
	for _, step := range script {
		var cmd struct {
			Execute, ID string
			Arguments   map[string]string
		}
		if err := reader.Decode(&cmd); err != nil {
			return err
		}
		if cmd.Execute != step.name || cmd.ID != step.name || !maps.Equal(cmd.Arguments, step.args) {
			return fmt.Errorf("unexpected command %+v, want %s %v", cmd, step.name, step.args)
		}
		if _, err := fmt.Fprintln(conn, step.reply); err != nil {
			return err
		}
	}
	return nil
}

func TestMonitorAndGuestMustAgreeOnRemoval(t *testing.T) {
	const ready = "SCARLETT_HOTPLUG_READY\n"
	const success = "SCARLETT_HOTPLUG_BOUND\nSCARLETT_VIRTUAL_HOTPLUG_OK\nreboot: Power down\n"
	const refusal = "guest check: port06: connected xHCI port\nreboot: Power down\n"
	const deleted = `{"event":"DEVICE_DELETED","data":{"device":"stock-audio"}}`
	const other = `{"event":"DEVICE_DELETED","data":{"device":"other"}}`
	const ack = `{"id":"device_del","return":{}}`
	for _, tc := range []struct {
		name, port, serial, removal string
		ok                          bool
	}{
		{"event before reply", "1", success, deleted + "\n" + ack, true},
		{"event after reply", "1", success, ack + "\n" + other + "\n" + deleted, true},
		{"unrelated deletion", "1", success, ack + "\n" + other, false},
		{"stale reply", "1", success, `{"id":"device_add","return":{}}`, false},
		{"refused removal", "1", success, `{"id":"device_del","error":{"class":"DeviceNotFound"}}`, false},
		{"missing shutdown", "1", strings.TrimSuffix(success, "reboot: Power down\n"), deleted + "\n" + ack, false},
		{"kernel warning", "1", success + "WARNING: unexpected\n", deleted + "\n" + ack, false},
		{"ordinary debug line", "1", success + "DEBUG: fixture\n", deleted + "\n" + ack, true},
		{"interleaved failure after shutdown", "1", success + "console: guest check: unexpected refusal\n", deleted + "\n" + ack, false},
		{"wrong connector", "2", refusal, "", true},
		{"oom after expected refusal", "2", refusal + "Out of memory: Killed process 123 (fixture-victim)\n", "", false},
		{"late prefixed binding", "2", refusal + "console: SCARLETT_HOTPLUG_BOUND\n", "", false},
		{"empty after add", "2", "guest check: port05: expected connected virtual audio device\nreboot: Power down\n", "", false},
		{"wrong connector bound", "2", success, "", false},
	} {
		t.Run(tc.name, func(t *testing.T) {
			steps := []exchange{
				{"qmp_capabilities", nil, `{"id":"qmp_capabilities","return":{}}`},
				{"device_add", map[string]string{
					"driver": "usb-audio", "id": "stock-audio", "bus": "xhci.0", "port": tc.port, "audiodev": "silent",
				}, `{"id":"device_add","return":{}}`},
			}
			if tc.removal != "" {
				steps = append(steps, exchange{"device_del", map[string]string{"id": "stock-audio"}, tc.removal})
			}
			client, server := net.Pipe()
			done := make(chan error, 1)
			go func() { done <- simulate(server, steps) }()
			err := compare(strings.NewReader(ready+tc.serial), tc.port, func() (net.Conn, error) {
				return client, nil
			})
			client.Close()
			if simErr := <-done; simErr != nil {
				t.Fatal(simErr)
			}
			if (err == nil) != tc.ok {
				t.Fatalf("comparison result: %v", err)
			}
		})
	}
}

func TestGuestMustReachReadyBeforeMonitor(t *testing.T) {
	for _, text := range []string{"", "SCARLETT_HOTPLUG_BOUND\n", "reboot: Power down\n"} {
		if err := compare(strings.NewReader(text), "1", func() (net.Conn, error) {
			t.Error("unexpected monitor connection")
			return nil, errors.New("unexpected monitor connection")
		}); err == nil {
			t.Fatalf("accepted partial guest output %q", text)
		}
	}
	if err := compare(strings.NewReader("SCARLETT_HOTPLUG_READY\n"), "1", func() (net.Conn, error) {
		return nil, io.ErrClosedPipe
	}); !errors.Is(err, io.ErrClosedPipe) {
		t.Fatalf("lost monitor connection error: %v", err)
	}
}

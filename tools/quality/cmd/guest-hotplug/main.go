// guest-hotplug drives the pinned virtual stock hotplug comparison.
package main

import (
	"bufio"
	"errors"
	"fmt"
	"io"
	"net"
	"os"
	"strings"
	"time"
)

func compare(serial io.Reader, port string, connect func() (net.Conn, error)) error {
	const ready = "SCARLETT_HOTPLUG_READY"
	const bound = "SCARLETT_HOTPLUG_BOUND"
	const shutdown = "reboot: Power down"
	expected := []string{ready, bound, "SCARLETT_VIRTUAL_HOTPLUG_OK", shutdown}
	switch port {
	case "1":
	case "2":
		expected = []string{ready, "guest check: port05: expected connected virtual audio device", shutdown}
	default:
		return errors.New("expected virtual connector 1 or 2")
	}

	var q *monitor
	log := bufio.NewScanner(serial)
	for log.Scan() {
		line := strings.TrimSuffix(log.Text(), "\r")
		if strings.Contains(line, "Kernel panic") || strings.Contains(line, "BUG:") || strings.Contains(line, "WARNING:") {
			return fmt.Errorf("kernel diagnostic: %s", line)
		}
		if !strings.HasPrefix(line, "SCARLETT_") && !strings.HasPrefix(line, "guest check:") && line != shutdown {
			continue
		}
		if len(expected) == 0 || line != expected[0] {
			return fmt.Errorf("unexpected guest outcome: %s", line)
		}
		expected = expected[1:]
		switch line {
		case ready:
			conn, err := connect()
			if err != nil {
				return err
			}
			defer conn.Close()
			q, err = openMonitor(conn)
			if err != nil {
				return err
			}
			err = q.command("device_add", map[string]string{
				"driver": "usb-audio", "id": deviceID, "bus": "xhci.0", "port": port, "audiodev": "silent",
			})
			if err != nil {
				return err
			}
		case bound:
			if err := q.remove(); err != nil {
				return err
			}
		}
	}
	if err := log.Err(); err != nil {
		return err
	}
	if len(expected) != 0 {
		return fmt.Errorf("missing guest outcome: %s", expected[0])
	}
	return nil
}

func main() {
	if len(os.Args) != 3 {
		fmt.Fprintln(os.Stderr, "usage: guest-hotplug QMP-SOCKET VIRTUAL-CONNECTOR")
		os.Exit(2)
	}
	err := compare(os.Stdin, os.Args[2], func() (net.Conn, error) {
		return net.DialTimeout("unix", os.Args[1], 3*time.Second)
	})
	if err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
}

// guest-hotplug drives the pinned virtual stock hotplug comparison.
package main

import (
	"errors"
	"fmt"
	"io"
	"net"
	"os"
	"time"

	"scarlett-rs/quality/internal/guestboot"
)

func compare(serial io.Reader, port string, connect func() (net.Conn, error)) error {
	const ready = "SCARLETT_HOTPLUG_READY"
	const bound = "SCARLETT_HOTPLUG_BOUND"
	expected := []string{ready, bound, "SCARLETT_VIRTUAL_HOTPLUG_OK"}
	switch port {
	case "1":
	case "2":
		expected = []string{ready, "guest check: port06: connected xHCI port"}
	default:
		return errors.New("expected virtual connector 1 or 2")
	}

	var q *monitor
	var conn net.Conn
	err := guestboot.Check(serial, expected, func(line string) error {
		switch line {
		case ready:
			var err error
			conn, err = connect()
			if err != nil {
				return err
			}
			q, err = openMonitor(conn)
			if err != nil {
				return err
			}
			return q.command("device_add", map[string]string{
				"driver": "usb-audio", "id": deviceID, "bus": "xhci.0", "port": port, "audiodev": "silent",
			})
		case bound:
			return q.remove()
		}
		return nil
	})
	if conn != nil {
		conn.Close()
	}
	return err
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

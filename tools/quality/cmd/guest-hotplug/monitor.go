package main

import (
	"encoding/json"
	"errors"
	"fmt"
	"net"
	"time"
)

const deviceID = "stock-audio"

type reply struct {
	ID     string
	Return map[string]json.RawMessage
	Error  *struct{ Class string }
	Event  string
	Data   struct{ Device string }
}

type monitor struct {
	conn    net.Conn
	read    *json.Decoder
	write   *json.Encoder
	deleted bool
}

func openMonitor(conn net.Conn) (*monitor, error) {
	q := &monitor{conn: conn, read: json.NewDecoder(conn), write: json.NewEncoder(conn)}
	if err := conn.SetDeadline(time.Now().Add(5 * time.Second)); err != nil {
		return nil, err
	}
	var greeting struct{ QMP map[string]json.RawMessage }
	if err := q.read.Decode(&greeting); err != nil {
		return nil, err
	}
	if greeting.QMP == nil {
		return nil, errors.New("missing QMP greeting")
	}
	return q, q.command("qmp_capabilities", nil)
}

func (q *monitor) command(name string, args map[string]string) error {
	if err := q.conn.SetDeadline(time.Now().Add(5 * time.Second)); err != nil {
		return err
	}
	if err := q.write.Encode(struct {
		Execute   string            `json:"execute"`
		Arguments map[string]string `json:"arguments,omitempty"`
		ID        string            `json:"id"`
	}{name, args, name}); err != nil {
		return err
	}
	for {
		var r reply
		if err := q.read.Decode(&r); err != nil {
			return err
		}
		if r.Event != "" {
			// A successful deletion event may arrive before the command reply.
			if name == "device_del" && r.Event == "DEVICE_DELETED" && r.Data.Device == deviceID {
				q.deleted = true
			}
			continue
		}
		if r.ID != name {
			return fmt.Errorf("unexpected QMP reply id %q for %s", r.ID, name)
		}
		if r.Error != nil {
			return fmt.Errorf("QMP %s refused: %s", name, r.Error.Class)
		}
		if r.Return == nil {
			return fmt.Errorf("missing QMP result for %s", name)
		}
		return nil
	}
}

func (q *monitor) remove() error {
	if err := q.command("device_del", map[string]string{"id": deviceID}); err != nil {
		return err
	}
	for !q.deleted {
		var r reply
		if err := q.read.Decode(&r); err != nil {
			return err
		}
		if r.Event == "" {
			return errors.New("unexpected QMP reply while waiting for device deletion")
		}
		q.deleted = r.Event == "DEVICE_DELETED" && r.Data.Device == deviceID
	}
	return nil
}

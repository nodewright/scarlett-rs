package main

import (
	"fmt"
	"time"
)

// The host issues QMP add/remove only after the corresponding marker. USB
// enumeration and stock probe may lag an already successful QMP command.
func waitForHotplug(check func() error) error {
	deadline := time.Now().Add(8 * time.Second)
	for {
		err := check()
		if err == nil || time.Now().After(deadline) {
			return err
		}
		time.Sleep(10 * time.Millisecond)
	}
}

func checkStockHotplug(bound bool) error {
	if !bound {
		return requireEmptyUSB("/sys")
	}
	if err := requireEmptyUSB("/sys"); err != nil {
		return err
	}
	fmt.Println("SCARLETT_HOTPLUG_READY")
	if err := waitForHotplug(func() error { return requireVirtualAudio("/sys", true) }); err != nil {
		return err
	}
	fmt.Println("SCARLETT_HOTPLUG_BOUND")
	return waitForHotplug(func() error { return requireEmptyUSB("/sys") })
}

package main

import (
	"fmt"
	"io"
	"os"
	"time"
)

const kmemleakPath = "/sys/kernel/debug/kmemleak"

func scanAfterStockUnload() error {
	// Linux 7.3 only reports objects at least five seconds old. A first
	// scan can set the checksum of an unreferenced object without reporting it.
	time.Sleep(6 * time.Second)
	control, err := os.OpenFile(kmemleakPath, os.O_WRONLY, 0)
	if err != nil {
		return err
	}
	defer control.Close()
	return scanAndCheckKmemleak(control, kmemleakPath)
}

func scanAndCheckKmemleak(control io.Writer, reportPath string) error {
	// The debugfs handler accepts only the first command in each write.
	for range 2 {
		if _, err := io.WriteString(control, "scan\n"); err != nil {
			return fmt.Errorf("request kmemleak scan: %w", err)
		}
	}
	return checkKmemleakReport(reportPath)
}

func checkKmemleakReport(path string) error {
	report, err := os.Open(path)
	if err != nil {
		return err
	}
	defer report.Close()
	// Only distinguish a report from EOF; never log kernel memory or addresses.
	var first [1]byte
	_, err = io.ReadFull(report, first[:])
	switch err {
	case io.EOF:
		return nil
	case nil:
		return fmt.Errorf("kmemleak reported an unreferenced object after stock unload")
	default:
		return fmt.Errorf("read kmemleak report: %w", err)
	}
}

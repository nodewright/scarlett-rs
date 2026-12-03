package main

import "os"

func checkKmemleakReport(path string) error {
	_, err := os.Stat(path)
	return err
}

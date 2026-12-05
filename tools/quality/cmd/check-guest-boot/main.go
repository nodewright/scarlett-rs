// check-guest-boot validates the serial output of a completed instrumented boot.
package main

import (
	"bufio"
	"fmt"
	"io"
	"os"
	"regexp"
	"slices"
	"strings"
)

const powerDown = "reboot: Power down"

var kernelDiagnostic = regexp.MustCompile(`\b(?:BUG:|WARNING:|Kernel panic)`)

func checkBoot(serial io.Reader, outcomes []string) error {
	expected := append(slices.Clone(outcomes), powerDown)
	log := bufio.NewScanner(serial)
	for log.Scan() {
		line := strings.TrimSuffix(log.Text(), "\r")
		if diagnostic := kernelDiagnostic.FindString(line); diagnostic != "" {
			return fmt.Errorf("kernel diagnostic in guest log: %s", diagnostic)
		}
		if !strings.Contains(line, "SCARLETT_") && !strings.Contains(line, "guest check:") &&
			!strings.Contains(line, powerDown) {
			continue
		}
		if len(expected) == 0 || line != expected[0] {
			return fmt.Errorf("unexpected guest outcome: %s", line)
		}
		expected = expected[1:]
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
	outcomes := os.Args[1:]
	if len(outcomes) == 0 {
		fmt.Fprintln(os.Stderr, "usage: check-guest-boot EXPECTED-OUTCOME [...] < serial.log")
		os.Exit(2)
	}
	if err := checkBoot(os.Stdin, outcomes); err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
	for _, line := range outcomes {
		fmt.Println(line)
	}
	fmt.Println(powerDown)
}

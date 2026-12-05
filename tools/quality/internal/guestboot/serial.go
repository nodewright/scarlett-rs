// Package guestboot checks the ordered serial outcomes of an instrumented guest.
package guestboot

import (
	"bufio"
	"fmt"
	"io"
	"regexp"
	"slices"
	"strings"
)

const PowerDown = "reboot: Power down"

// Match only the diagnostic prefix: allocator masks and victim details belong
// to the retained serial log, not to the checker's error message.
var kernelDiagnostic = regexp.MustCompile(`\b(?:BUG:|WARNING:|Kernel panic|` +
	`page allocation failure: order:|invoked oom-killer: gfp_mask=|` +
	`(?:Out of memory(?: \(oom_kill_allocating_task\))?|Memory cgroup out of memory): Killed process\b)`)

// Check requires each outcome in order, then PowerDown, and reads through EOF.
// If supplied, matched may drive the next guest action after an exact match.
func Check(serial io.Reader, outcomes []string, matched func(string) error) error {
	expected := append(slices.Clone(outcomes), PowerDown)
	log := bufio.NewScanner(serial)
	for log.Scan() {
		line := strings.TrimSuffix(log.Text(), "\r")
		if diagnostic := kernelDiagnostic.FindString(line); diagnostic != "" {
			return fmt.Errorf("kernel diagnostic in guest log: %s", diagnostic)
		}
		if !strings.Contains(line, "SCARLETT_") && !strings.Contains(line, "guest check:") &&
			!strings.Contains(line, PowerDown) {
			continue
		}
		if len(expected) == 0 || line != expected[0] {
			return fmt.Errorf("unexpected guest outcome: %s", line)
		}
		expected = expected[1:]
		if matched != nil {
			if err := matched(line); err != nil {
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

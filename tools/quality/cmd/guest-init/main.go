// guest-init is PID 1 in the diskless, no-passthrough verification guest.
package main

import "fmt"

func verifyConfig(data []byte, digest string) error {
	return nil
}

func main() {
	fmt.Println("unverified guest")
}

// guest-init is PID 1 in the diskless, no-passthrough verification guest.
package main

import (
	"compress/gzip"
	"crypto/sha256"
	"fmt"
	"io"
	"os"
	"path/filepath"
	"strings"
	"syscall"
)

// Set by the guest build from the reviewed profile.
var expectedConfig, expectedRelease string

var required = []string{
	"CONFIG_RUST=y", "CONFIG_KASAN=y", "CONFIG_KASAN_GENERIC=y",
	"CONFIG_PROVE_LOCKING=y", "CONFIG_LOCKDEP=y", "CONFIG_DEBUG_KMEMLEAK=y",
	"CONFIG_BUG=y", "CONFIG_MODULES=y", "CONFIG_MODULE_UNLOAD=y",
	"CONFIG_USB_XHCI_PCI=y", "CONFIG_SND_PCM=m", "CONFIG_SND_USB_AUDIO=m",
}

func verifyConfig(data []byte, digest string) error {
	if actual := fmt.Sprintf("%x", sha256.Sum256(data)); actual != digest {
		return fmt.Errorf("booted config digest %s, expected %s", actual, digest)
	}
	lines := "\n" + string(data) + "\n"
	for _, line := range required {
		if !strings.Contains(lines, "\n"+line+"\n") {
			return fmt.Errorf("booted kernel missing %s", line)
		}
	}
	return nil
}

func checkGuest() error {
	for _, fs := range []struct{ kind, path string }{
		{"proc", "/proc"}, {"sysfs", "/sys"}, {"debugfs", "/sys/kernel/debug"},
	} {
		if err := syscall.Mount(fs.kind, fs.path, fs.kind, 0, ""); err != nil {
			return fmt.Errorf("mount %s: %w", fs.kind, err)
		}
	}
	release, err := os.ReadFile("/proc/sys/kernel/osrelease")
	if err != nil {
		return err
	}
	if strings.TrimSpace(string(release)) != expectedRelease {
		return fmt.Errorf("unexpected kernel %q", release)
	}
	config, err := os.Open("/proc/config.gz")
	if err != nil {
		return err
	}
	defer config.Close()
	r, err := gzip.NewReader(config)
	if err != nil {
		return err
	}
	defer r.Close()
	data, err := io.ReadAll(r)
	if err != nil {
		return err
	}
	if err := verifyConfig(data, expectedConfig); err != nil {
		return err
	}
	if _, err := os.Stat("/sys/kernel/debug/kmemleak"); err != nil {
		return fmt.Errorf("kmemleak interface: %w", err)
	}
	controllers, err := filepath.Glob("/sys/bus/pci/drivers/xhci_hcd/0000:*")
	if err != nil || len(controllers) != 1 {
		return fmt.Errorf("expected one bound virtual xHCI controller: %v", controllers)
	}
	hubs, err := filepath.Glob("/sys/bus/usb/devices/*/idVendor")
	if err != nil || len(hubs) != 2 {
		return fmt.Errorf("expected only the two virtual root hubs, got %d devices", len(hubs))
	}
	for _, id := range hubs {
		if !strings.HasPrefix(filepath.Base(filepath.Dir(id)), "usb") {
			return fmt.Errorf("unexpected non-root USB device")
		}
	}
	taint, err := os.ReadFile("/proc/sys/kernel/tainted")
	if err != nil || strings.TrimSpace(string(taint)) != "0" {
		return fmt.Errorf("expected untainted kernel, got %q (%v)", taint, err)
	}
	fmt.Printf("guest kernel %s config %s\n", expectedRelease, expectedConfig)
	fmt.Println(strings.Join(required, " "))
	fmt.Println("SCARLETT_NO_DEVICE_BOOT_OK")
	return nil
}

func main() {
	if os.Getpid() != 1 || expectedConfig == "" || expectedRelease == "" {
		fmt.Fprintln(os.Stderr, "expected the pinned guest init as PID 1")
		os.Exit(1)
	}
	if err := checkGuest(); err != nil {
		fmt.Fprintln(os.Stderr, "guest check:", err)
		os.Exit(1)
	}
	if err := syscall.Reboot(syscall.LINUX_REBOOT_CMD_POWER_OFF); err != nil {
		panic(err)
	}
}

// guest-init is PID 1 in the diskless, no-passthrough verification guest.
package main

import (
	"compress/gzip"
	"crypto/sha256"
	"fmt"
	"io"
	"os"
	"os/exec"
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

// Exercise the in-tree module on the empty virtual bus before any passthrough.
func stockModuleRoundTrip() error {
	const driver = "/sys/bus/usb/drivers/snd-usb-audio"
	if err := requireNoModules(driver); err != nil {
		return fmt.Errorf("before stock load: %w", err)
	}
	if err := busybox("depmod", "-a"); err != nil {
		return err
	}
	if err := busybox("modprobe", "snd-usb-audio"); err != nil {
		return err
	}
	owner, err := filepath.EvalSymlinks(driver + "/module")
	if err != nil {
		return fmt.Errorf("resolve stock USB driver owner: %w", err)
	}
	if owner != "/sys/module/snd_usb_audio" {
		return fmt.Errorf("unexpected stock USB driver owner %q", owner)
	}
	if err := busybox("modprobe", "-r", "snd-usb-audio"); err != nil {
		return err
	}
	return requireNoModules(driver)
}

func busybox(args ...string) error {
	if output, err := exec.Command("/busybox", args...).CombinedOutput(); err != nil {
		return fmt.Errorf("%s: %w: %s", strings.Join(args, " "), err, output)
	}
	return nil
}

func requireNoModules(driver string) error {
	if _, err := os.Lstat(driver); err == nil {
		return fmt.Errorf("unexpected registered driver %s", driver)
	} else if !os.IsNotExist(err) {
		return err
	}
	data, err := os.ReadFile("/proc/modules")
	if err != nil {
		return err
	}
	if len(data) != 0 {
		return fmt.Errorf("expected no loaded modules: %s", data)
	}
	return nil
}

func requireEmptyUSB(sys string) error {
	controllers, err := filepath.Glob(filepath.Join(sys, "bus/pci/drivers/xhci_hcd/0000:*"))
	if err != nil || len(controllers) != 1 {
		return fmt.Errorf("expected one bound virtual xHCI controller: %v", controllers)
	}
	ports := filepath.Join(sys, "kernel/debug/usb/xhci", filepath.Base(controllers[0]), "ports")
	if err := requireEmptyPorts(ports); err != nil {
		return err
	}
	hubs, err := filepath.Glob(filepath.Join(sys, "bus/usb/devices/*/idVendor"))
	if err != nil || len(hubs) != 2 {
		return fmt.Errorf("expected only the two virtual root hubs, got %d devices", len(hubs))
	}
	for _, id := range hubs {
		if !strings.HasPrefix(filepath.Base(filepath.Dir(id)), "usb") {
			return fmt.Errorf("unexpected non-root USB device")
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
	if _, err := os.Stat(kmemleakPath); err != nil {
		return fmt.Errorf("kmemleak interface: %w", err)
	}
	if err := requireEmptyUSB("/sys"); err != nil {
		return err
	}
	if err := requireLockdep("/proc"); err != nil {
		return fmt.Errorf("before stock load: %w", err)
	}
	if err := stockModuleRoundTrip(); err != nil {
		return err
	}
	if err := requireEmptyUSB("/sys"); err != nil {
		return fmt.Errorf("after stock unload: %w", err)
	}
	if err := scanAfterStockUnload(); err != nil {
		return err
	}
	if err := requireLockdep("/proc"); err != nil {
		return fmt.Errorf("after stock unload: %w", err)
	}
	taint, err := os.ReadFile("/proc/sys/kernel/tainted")
	if err != nil || strings.TrimSpace(string(taint)) != "0" {
		return fmt.Errorf("expected untainted kernel, got %q (%v)", taint, err)
	}
	fmt.Printf("guest kernel %s config %s\n", expectedRelease, expectedConfig)
	fmt.Println(strings.Join(required, " "))
	fmt.Println("SCARLETT_STOCK_MODULE_ROUNDTRIP_OK")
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
	}
	// PID 1 must power down even on rejection. The launcher checks the
	// specific serial outcome; a clean shutdown alone never qualifies a boot.
	if err := syscall.Reboot(syscall.LINUX_REBOOT_CMD_POWER_OFF); err != nil {
		panic(err)
	}
}

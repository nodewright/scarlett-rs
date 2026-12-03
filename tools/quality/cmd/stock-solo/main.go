// stock-solo checks the stock driver and PCM state at one physical USB port.
package main

import (
	"fmt"
	"io"
	"os"
	"path/filepath"
	"regexp"
	"strings"
)

var (
	physicalPort = regexp.MustCompile(`^[1-9][0-9]*-[1-9][0-9]*(\.[1-9][0-9]*)*$`)
	cardName     = regexp.MustCompile(`^card[0-9]+$`)
	pcmName      = regexp.MustCompile(`^pcm[0-9]+[cp]$`)
	subName      = regexp.MustCompile(`^sub[0-9]+$`)
)

func requireValue(path, want string) error {
	value, err := os.ReadFile(path)
	if err != nil {
		return err
	}
	if strings.TrimSpace(string(value)) != want {
		return fmt.Errorf("%s: expected %s", path, want)
	}
	return nil
}

func requireSame(path string, want os.FileInfo) error {
	found, err := os.Stat(path)
	if err != nil {
		return err
	}
	if !os.SameFile(found, want) {
		return fmt.Errorf("unexpected owner or attachment at %s", path)
	}
	return nil
}

// Keep the opened directory as the lookup root. A hotplug can reuse the port
// name or card number while reads from the two Linux filesystems are in flight.
func fdPath(dir *os.File) string {
	return fmt.Sprintf("/proc/self/fd/%d", dir.Fd())
}

func soundCard(sound string) (string, error) {
	entries, err := os.ReadDir(sound)
	if err != nil {
		return "", err
	}
	var card string
	for _, entry := range entries {
		if cardName.MatchString(entry.Name()) {
			if card != "" {
				return "", fmt.Errorf("multiple cards on control interface")
			}
			card = entry.Name()
		}
	}
	if card == "" {
		return "", fmt.Errorf("no card on control interface")
	}
	return card, nil
}

func requireLine(path, want string) error {
	file, err := os.Open(path)
	if err != nil {
		return err
	}
	defer file.Close()
	// A busy PCM may list client details. Read only enough to match the
	// expected line and EOF, and never copy the observed value into errors.
	prefix, err := io.ReadAll(io.LimitReader(file, int64(len(want)+2)))
	if err != nil {
		return err
	}
	if string(prefix) != want+"\n" {
		return fmt.Errorf("%s: expected %q", path, want)
	}
	return nil
}

func checkPCMs(card string) error {
	entries, err := os.ReadDir(card)
	if err != nil {
		return err
	}
	var capture, playback bool
	for _, entry := range entries {
		pcm := entry.Name()
		if !pcmName.MatchString(pcm) {
			continue
		}
		subs, err := os.ReadDir(filepath.Join(card, pcm))
		if err != nil {
			return err
		}
		found := false
		for _, sub := range subs {
			if subName.MatchString(sub.Name()) {
				if err := requireLine(filepath.Join(card, pcm, sub.Name(), "status"), "closed"); err != nil {
					return err
				}
				found = true
			}
		}
		if !found {
			return fmt.Errorf("%s: no PCM substreams", pcm)
		}
		if strings.HasSuffix(pcm, "c") {
			capture = true
		} else {
			playback = true
		}
	}
	if !capture || !playback {
		return fmt.Errorf("expected both capture and playback PCMs on %s", card)
	}
	return nil
}

func checkSoloDevice(device string) error {
	for _, attr := range []struct{ name, want string }{
		{"idVendor", "1235"}, {"idProduct", "8211"}, {"speed", "480"}, {"bConfigurationValue", "1"},
	} {
		if err := requireValue(filepath.Join(device, attr.name), attr.want); err != nil {
			return err
		}
	}
	return nil
}

func checkStockInterfaces(device, port string, stock os.FileInfo, alt string) error {
	for _, index := range []string{"0", "1", "2"} {
		intf := filepath.Join(device, port+":1."+index)
		if err := requireSame(filepath.Join(intf, "driver"), stock); err != nil {
			return err
		}
		if index != "0" {
			if err := requireValue(filepath.Join(intf, "bAlternateSetting"), alt); err != nil {
				return err
			}
		}
	}
	return nil
}

type stockObservation struct {
	card, address string
}

func observeStock(sys, asound, port, duplexRate string) (*stockObservation, error) {
	if !physicalPort.MatchString(port) {
		return nil, fmt.Errorf("expected a physical USB port such as 7-4 or 7-4.1")
	}
	portPath := filepath.Join(sys, "bus/usb/devices", port)
	attached, err := os.Open(portPath)
	if err != nil {
		return nil, err
	}
	defer attached.Close()
	device := fdPath(attached)
	if err := checkSoloDevice(device); err != nil {
		return nil, err
	}
	driverPath := filepath.Join(sys, "bus/usb/drivers/snd-usb-audio")
	driver, err := os.Open(driverPath)
	if err != nil {
		return nil, err
	}
	defer driver.Close()
	stock, err := driver.Stat()
	if err != nil {
		return nil, err
	}
	alt := "0"
	check := checkPCMs
	if duplexRate != "" {
		alt = "1"
		check = func(card string) error { return checkDuplexPCMs(card, duplexRate) }
	}
	if err := checkStockInterfaces(device, port, stock, alt); err != nil {
		return nil, err
	}
	sound := filepath.Join(device, port+":1.0", "sound")
	card, err := soundCard(sound)
	if err != nil {
		return nil, err
	}
	cardDir, err := os.Open(filepath.Join(sound, card))
	if err != nil {
		return nil, err
	}
	defer cardDir.Close()
	owner, err := cardDir.Stat()
	if err != nil {
		return nil, err
	}
	class := filepath.Join(sys, "class/sound", card)
	procPath := filepath.Join(asound, card)
	procCard, err := os.Open(procPath)
	if err != nil {
		return nil, err
	}
	defer procCard.Close()
	if err := requireSame(class, owner); err != nil {
		return nil, err
	}
	address, err := checkCardAddressAndPCMs(device, port, fdPath(procCard), check)
	if err != nil {
		return nil, err
	}
	if err := checkSoloDevice(device); err != nil {
		return nil, err
	}
	if err := checkStockInterfaces(device, port, stock, alt); err != nil {
		return nil, err
	}
	currentCard, err := soundCard(sound)
	if err != nil {
		return nil, err
	}
	if currentCard != card {
		return nil, fmt.Errorf("control interface card changed from %s to %s", card, currentCard)
	}
	for _, binding := range []struct {
		path string
		dir  *os.File
	}{
		{driverPath, driver}, {filepath.Join(sound, card), cardDir},
		{class, cardDir}, {procPath, procCard}, {portPath, attached},
	} {
		opened, err := binding.dir.Stat()
		if err != nil {
			return nil, err
		}
		if err := requireSame(binding.path, opened); err != nil {
			return nil, err
		}
	}
	return &stockObservation{card: card, address: address}, nil
}

// The one-argument form always checks for idle, including when a previously
// used duplex rate is still present in the caller's environment.
func stockArgs(args []string) (port, duplexRate string, ok bool) {
	if len(args) == 1 {
		return args[0], "", true
	}
	if len(args) == 3 && args[1] == "--duplex-rate" {
		switch args[2] {
		case "44100", "48000", "88200", "96000", "176400", "192000":
			return args[0], args[2], true
		}
	}
	return "", "", false
}

func main() {
	port, duplexRate, ok := stockArgs(os.Args[1:])
	if !ok {
		fmt.Fprintln(os.Stderr, "usage: stock-solo USB-PORT [--duplex-rate HZ]")
		os.Exit(2)
	}
	observed, err := observeStock("/sys", "/proc/asound", port, duplexRate)
	if err != nil {
		fmt.Fprintln(os.Stderr, "stock Solo:", err)
		os.Exit(1)
	}
	state := "streaming altsettings 0, playback and capture closed"
	if duplexRate != "" {
		state = fmt.Sprintf("streaming altsettings 1, playback and capture RUNNING, stereo S32_LE at %s Hz", duplexRate)
	}
	fmt.Printf("Stock Solo port %s, %s: %s; USB %s\n", port, observed.card, state, observed.address)
}

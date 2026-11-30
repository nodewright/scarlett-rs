// lifecycle-traces emits the action and expected state from each Quint ITF step.
// It does not implement transitions; the Rust replay test drives Lifecycle::apply.
package main

import (
	"bufio"
	"encoding/json"
	"fmt"
	"io"
	"log"
	"os"
	"os/exec"
	"path/filepath"
	"strconv"
)

const samples = 1000
const steps = 24

type itfInt struct {
	Value string `json:"#bigint"`
}

func emitTrace(w io.Writer, path string) error {
	data, err := os.ReadFile(path)
	if err != nil {
		return err
	}
	var trace struct {
		States []struct {
			Action string `json:"mbt::actionTaken"`
			State  struct {
				Phase         string
				Refs, Pending itfInt
			}
		}
	}
	if err := json.Unmarshal(data, &trace); err != nil {
		return err
	}
	if len(trace.States) != steps+1 {
		return fmt.Errorf("expected init and %d transitions, got %d states", steps, len(trace.States))
	}
	for index, s := range trace.States {
		if (index == 0) != (s.Action == "init") {
			return fmt.Errorf("unexpected action %q at state %d", s.Action, index)
		}
		if _, err := fmt.Fprintf(w, "%s\t%s\t%s\t%s\n", s.Action, s.State.Phase, s.State.Refs.Value, s.State.Pending.Value); err != nil {
			return err
		}
	}
	return nil
}

func batch(w io.Writer, spec string, seed int) error {
	dir, err := os.MkdirTemp("", "scarlett-itf-*")
	if err != nil {
		return err
	}
	defer os.RemoveAll(dir)
	cmd := exec.Command("quint", "run", spec, "--backend=rust", "--mbt", "--verbosity=0",
		"--seed", strconv.Itoa(seed), "--max-samples", strconv.Itoa(samples),
		"--n-traces", strconv.Itoa(samples), "--max-steps", strconv.Itoa(steps),
		"--out-itf", filepath.Join(dir, "trace_{seq}.json"))
	cmd.Stderr = os.Stderr
	if err := cmd.Run(); err != nil {
		return err
	}
	for i := range samples {
		if err := emitTrace(w, filepath.Join(dir, fmt.Sprintf("trace_%d.json", i))); err != nil {
			return fmt.Errorf("trace %d: %w", i, err)
		}
	}
	return nil
}

func main() {
	if len(os.Args) != 2 {
		log.Fatal("usage: lifecycle-traces MODEL.qnt")
	}
	w := bufio.NewWriter(os.Stdout)
	for seed := 1; seed <= 10; seed++ {
		if err := batch(w, os.Args[1], seed); err != nil {
			log.Fatalf("seed %d: %v", seed, err)
		}
	}
	if err := w.Flush(); err != nil {
		log.Fatal(err)
	}
}

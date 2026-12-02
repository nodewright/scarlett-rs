import Std

/-! Reference arithmetic for ADR-010, not a device or production clock model.
    Time is an unbounded count of ideal 125 µs microframes; no jitter or losses. -/
namespace Scarlett.IdealClock

def framesThrough (n rate : Nat) : Nat := n * rate / 8000

def packetFrames (n rate : Nat) : Nat :=
  framesThrough (n + 1) rate - framesThrough n rate

def Supported (rate : Nat) : Prop :=
  rate = 44100 ∨ rate = 48000 ∨ rate = 88200 ∨ rate = 96000 ∨
  rate = 176400 ∨ rate = 192000

/-- After any number of microframes, the deficit is less than one frame.
    The inequalities are scaled by 8000 to avoid rounding in the claim itself. -/
theorem cumulative_error (n rate : Nat) :
    framesThrough n rate * 8000 ≤ n * rate ∧
    n * rate < framesThrough n rate * 8000 + 8000 := by
  unfold framesThrough
  omega

/-- Every packet is between floor and ceiling of the nominal frame count;
    at the six Solo rates its 8-byte stereo frames fit the 200-byte endpoint. -/
theorem packet_bounds (n rate : Nat) (h : Supported rate) :
    rate / 8000 ≤ packetFrames n rate ∧
    packetFrames n rate ≤ (rate + 7999) / 8000 ∧
    packetFrames n rate * 8 ≤ 200 := by
  rcases h with h | h | h | h | h | h <;> subst rate <;>
    simp only [packetFrames, framesThrough, Nat.add_mul, Nat.one_mul] <;> omega

/-- The cumulative bound applies to the sum of actual model packets, including
    at fractional rates, rather than only to a separately rounded total. -/
def sent : Nat → Nat → Nat
  | 0, _ => 0
  | n + 1, rate => sent n rate + packetFrames n rate

theorem packets_telescope (n rate : Nat) : sent n rate = framesThrough n rate := by
  induction n with
  | zero => simp [sent, framesThrough]
  | succ n ih =>
    have monotone : framesThrough n rate ≤ framesThrough (n + 1) rate := by
      simp only [framesThrough, Nat.add_mul, Nat.one_mul]
      omega
    simp only [sent, ih, packetFrames]
    omega

/-- Frames sent in a trace window of `count` consecutive ideal microframes. -/
def windowFrames (start count rate : Nat) : Nat :=
  sent (start + count) rate - sent start rate

-- A capture beginning at microframe 1 must not restart the fractional phase.
#guard windowFrames 0 1 44100 == 5
#guard windowFrames 1 1 44100 == 6

/-- Without knowing the initial phase, the window sum is bounded by the floor
    and ceiling of its nominal total. The bounds coincide for integral totals. -/
theorem window_bounds (start count rate : Nat) :
    count * rate / 8000 ≤ windowFrames start count rate ∧
    windowFrames start count rate ≤ (count * rate + 7999) / 8000 := by
  simp only [windowFrames, packets_telescope, framesThrough, Nat.add_mul]
  omega

-- Pin the transitive axiom audit as part of the normal proof command.
/-- info: 'Scarlett.IdealClock.cumulative_error' depends on axioms: [propext, Classical.choice, Quot.sound] -/
#guard_msgs in
#print axioms cumulative_error
/-- info: 'Scarlett.IdealClock.packet_bounds' depends on axioms: [propext, Classical.choice, Quot.sound] -/
#guard_msgs in
#print axioms packet_bounds
/-- info: 'Scarlett.IdealClock.packets_telescope' depends on axioms: [propext, Quot.sound] -/
#guard_msgs in
#print axioms packets_telescope
/-- info: 'Scarlett.IdealClock.window_bounds' depends on axioms: [propext, Classical.choice, Quot.sound] -/
#guard_msgs in
#print axioms window_bounds

end Scarlett.IdealClock

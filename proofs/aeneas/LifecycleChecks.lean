import Lifecycle

open Aeneas Aeneas.Std lifecycle

namespace LifecycleChecks

set_option maxHeartbeats 4000000 in
/-- A negative acknowledgement never partially updates the owner. -/
theorem rejection_preserves (s next : Lifecycle) (e : Event)
    (h : s.apply e = .ok (false, next)) : s = next := by
  rcases s with ⟨p, power, n⟩
  cases p <;> cases e <;> by_cases hz : n = 0#u16 <;>
    simp [Lifecycle.apply, hz] at h <;>
    repeat' first | exact h | split at h | simp_all
  all_goals first
    | solve | cases heq : n - 1#u16 <;> simp_all
    | solve | cases heq : n + 1#u16 <;> simp_all

/-- Only the client start event from Prepared is accepted; rejection preserves
    the full state, even for unreachable combinations of counters and phase. -/
theorem start (p : Phase) (held : Bool) (pending : U16) :
    (Lifecycle.mk p held pending).apply .Start =
      match p with
      | .Prepared => .ok (true, ⟨.Running, held, pending⟩)
      | _ => .ok (false, ⟨p, held, pending⟩) := by
  cases p <;> by_cases h : pending = 0#u16 <;> simp [Lifecycle.apply, h]

/-- A drain acknowledgement cannot discard outstanding resources. -/
theorem drain_busy (p : Phase) (held : Bool) (pending : U16)
    (busy : held = true ∨ pending ≠ 0#u16) :
    (Lifecycle.mk p held pending).apply .Drained = .ok (false, ⟨p, held, pending⟩) := by
  cases p <;> cases held <;> by_cases h : pending = 0#u16 <;>
    simp_all [Lifecycle.apply]

theorem restored :
    (Lifecycle.mk .Suspended false 0#u16).apply .Restored = .ok (true, ⟨.Idle, false, 0#u16⟩) := by
  simp [Lifecycle.apply]

theorem recovered :
    (Lifecycle.mk .Recovering false 0#u16).apply .Drained = .ok (true, ⟨.Idle, false, 0#u16⟩) := by
  simp [Lifecycle.apply]

/-- Every event is accepted by the extracted Rust function; thread its returned
    state into the next call. A rejected event cannot be skipped. -/
inductive Accepts : Lifecycle → List Event → Lifecycle → Prop where
  | nil (s) : Accepts s [] s
  | cons {s next last e es} :
      s.apply e = .ok (true, next) → Accepts next es last → Accepts s (e :: es) last

/-- Destination of an uninterrupted stop, recovery, suspend or disconnect. -/
def drainTarget : Phase → Option Phase
  | .Stopping | .Recovering => some .Idle
  | .Suspending => some .Suspended
  | .Disconnecting => some .Detached
  | _ => none

private theorem retire_prefix {p target : Phase} (draining : drainTarget p = some target)
    (n : U16) (tail : List Event) (last : Lifecycle)
    (finish : Accepts ⟨p, true, 0#u16⟩ tail last) :
    Accepts ⟨p, true, n⟩ (List.replicate n.val .Retire ++ tail) last := by
  generalize count : n.val = k
  induction k generalizing n with
  | zero =>
    have hz : n = 0#u16 := by scalar_tac
    simpa [hz] using finish
  | succ k ih =>
    obtain ⟨pred, hsub, hcount⟩ : ∃ pred : U16, (n - 1#u16) = Result.ok pred ∧ pred.val = k := by
      have sub := U16.sub_spec (x := n) (y := 1#u16) (by scalar_tac)
      cases he : n - 1#u16 <;> simp_all
    have pos : n > 0#u16 := by scalar_tac
    have nz : n ≠ 0#u16 := by scalar_tac
    rw [List.replicate_succ, List.cons_append]
    apply Accepts.cons (next := ⟨p, true, pred⟩)
    · cases p <;> simp [drainTarget] at draining <;> simp [Lifecycle.apply, nz, pos, hsub]
    · exact ih pred hcount

/-- From a draining owner with power held for any outstanding requests, the
    retirements, any owed power release and the acknowledgement finish the drain. -/
theorem finishes_drain (p target : Phase) (held : Bool) (n : U16)
    (destination : drainTarget p = some target) (resources : n = 0#u16 ∨ held = true) :
    Accepts ⟨p, held, n⟩
      (List.replicate n.val .Retire ++ (if held then [.PowerReleased, .Drained] else [.Drained]))
      ⟨target, false, 0#u16⟩ := by
  have drained : (Lifecycle.mk p false 0#u16).apply .Drained =
      .ok (true, ⟨target, false, 0#u16⟩) := by
    cases p <;> simp [drainTarget] at destination <;> subst target <;> simp [Lifecycle.apply]
  cases held with
  | false =>
    have hz : n = 0#u16 := by simpa using resources
    subst n
    exact .cons drained (.nil _)
  | true =>
    apply retire_prefix destination
    have release : (Lifecycle.mk p true 0#u16).apply .PowerReleased =
        .ok (true, ⟨p, false, 0#u16⟩) := by
      cases p <;> simp [drainTarget] at destination <;> simp [Lifecycle.apply]
    exact .cons release (.cons drained (.nil _))

/-- info: 'LifecycleChecks.rejection_preserves' depends on axioms: [propext, Classical.choice, Quot.sound] -/
#guard_msgs in
#print axioms rejection_preserves
/-- info: 'LifecycleChecks.start' depends on axioms: [propext, Classical.choice, Quot.sound] -/
#guard_msgs in
#print axioms start
/-- info: 'LifecycleChecks.drain_busy' depends on axioms: [propext, Classical.choice, Quot.sound] -/
#guard_msgs in
#print axioms drain_busy
/-- info: 'LifecycleChecks.restored' depends on axioms: [propext, Classical.choice, Quot.sound] -/
#guard_msgs in
#print axioms restored
/-- info: 'LifecycleChecks.recovered' depends on axioms: [propext, Classical.choice, Quot.sound] -/
#guard_msgs in
#print axioms recovered
/-- info: 'LifecycleChecks.finishes_drain' depends on axioms: [propext, Classical.choice, Quot.sound] -/
#guard_msgs in
#print axioms finishes_drain

end LifecycleChecks

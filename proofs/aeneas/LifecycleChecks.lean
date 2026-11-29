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

end LifecycleChecks

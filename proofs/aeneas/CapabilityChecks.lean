import AudioProto

open Aeneas Aeneas.Std audio_proto

namespace CapabilityChecks

/-- Assigned positions from ABI-02, independent of the extracted discriminants. -/
def bit : Capability → Nat
  | .MicAir => 0
  | .InstHiZ => 1
  | .DirectMonitor => 2
  | .MsdModeLock => 3
  | .HardwareMeters => 4
  | .SpiPreampGain => 16
  | .Phantom48V => 17
  | .VariableGuitarZ => 18
  | .ReampMatrix => 19
  | .OnboardDsp => 20

private theorem mask_eq (c : Capability) :
    c.mask = .ok ⟨BitVec.twoPow 64 (bit c)⟩ := by
  cases c <;> simp [Capability.mask, lift, bit] <;> rfl

/-- A query succeeds and inspects exactly the assigned bit, including when
    the decoded mask also carries bits unknown to this protocol version. -/
theorem supports_exact (raw : U64) (c : Capability) :
    DeviceCaps.supports raw c = .ok (raw.bv.getLsbD (bit c)) := by
  simp only [DeviceCaps.supports, mask_eq, lift, bind_ok, Result.ok.injEq,
    bne_eq, beq_eq_decide, U64.eq_equiv_bv_eq, UScalar.bv_and]
  change (!decide (raw.bv &&& BitVec.twoPow 64 (bit c) = 0)) = _
  rw [BitVec.and_twoPow]
  cases raw.bv.getLsbD (bit c) <;> simp
  cases c <;> decide

/-- The public mask imported by a Rust client for each named capability. -/
def published : Capability → Result U64
  | .MicAir => CAP_MIC_AIR
  | .InstHiZ => CAP_INST_HIZ
  | .DirectMonitor => CAP_DIRECT_MONITOR
  | .MsdModeLock => CAP_MSD_MODE_LOCK
  | .HardwareMeters => CAP_HW_METERS
  | .SpiPreampGain => CAP_SPI_PREAMP_GAIN
  | .Phantom48V => CAP_PHANTOM_48V_SW
  | .VariableGuitarZ => CAP_VAR_GUITAR_Z
  | .ReampMatrix => CAP_REAMP_MATRIX
  | .OnboardDsp => CAP_ONBOARD_DSP

theorem published_exact (c : Capability) :
    published c = .ok ⟨BitVec.twoPow 64 (bit c)⟩ := by
  cases c <;> simp only [published, global_simps, mask_eq]

/-- The production ordinary-setter gate sees exactly the selected capability
    in the established mask. In particular no future bit can enable a switch. -/
theorem ordinary_switch_exact (raw : U64) (control : setter.Control) :
    control.supported_by raw = .ok (raw.bv.getLsbD (match control with
      | .Air => 0 | .Inst => 1 | .DirectMonitor => 2)) := by
  cases control <;> simp [setter.Control.supported_by, supports_exact, bit]

/-- info: 'CapabilityChecks.ordinary_switch_exact' depends on axioms: [propext, Classical.choice, Quot.sound] -/
#guard_msgs in
#print axioms ordinary_switch_exact

/-- info: 'CapabilityChecks.supports_exact' depends on axioms: [propext, Classical.choice, Quot.sound] -/
#guard_msgs in
#print axioms supports_exact
/-- info: 'CapabilityChecks.published_exact' depends on axioms: [propext, Classical.choice, Quot.sound] -/
#guard_msgs in
#print axioms published_exact

end CapabilityChecks

module driver_fsm {
  // Counts actual reservations and PM ownership independently of the phase.
  // Two outstanding requests suffice to exercise partial drains in the model;
  // the production induction harness also checks the entire u16 counter domain.
  var state: { phase: str, refs: int, pending: int }
  val quiet = state.pending == 0 and state.refs == 0
  val draining = Set("Stopping", "Suspending", "Recovering", "Disconnecting").contains(state.phase)
  action move(destination: str): bool = state' = state.with("phase", destination)
  action init = state' = { phase: "Detached", refs: 0, pending: 0 }
  action probe = all { state.phase == "Detached", move("Probing") }
  action ready = all { state.phase == "Probing", move("Idle") }
  action failed = all { state.phase == "Probing", move("Detached") }
  action prepare = all {
    state.phase == "Idle", state' = { ...state, phase: "Prepared", refs: state.refs + 1 }
  }
  action start = all { state.phase == "Prepared", move("Running") }
  action submit = all {
    state.phase == "Running", state.pending < 2, state' = state.with("pending", state.pending + 1)
  }
  action retire = all { state.pending > 0, state' = state.with("pending", state.pending - 1) }
  action stop = all { Set("Prepared", "Running").contains(state.phase), move("Stopping") }
  action xrun = all { state.phase == "Running", move("Recovering") }
  action suspend = all {
    Set("Idle", "Prepared", "Running", "Stopping", "Recovering").contains(state.phase), move("Suspending")
  }
  action unplug = all { state.phase != "Detached", move("Disconnecting") }
  action releasePower = all {
    draining, state.refs == 1, state.pending == 0, state' = state.with("refs", state.refs - 1)
  }
  action drained = all {
    draining, quiet, move(if (state.phase == "Disconnecting") "Detached"
                          else if (state.phase == "Suspending") "Suspended" else "Idle")
  }
  action restored = all { state.phase == "Suspended", move("Idle") }
  action restoreFailed = all { state.phase == "Suspended", move("Faulted") }
  action step = any {
    probe, ready, failed, prepare, start, submit, retire, stop, xrun, suspend, unplug,
    releasePower, drained, restored, restoreFailed
  }

  val inv01 = and {
    state.refs >= 0, state.refs <= 1, state.pending >= 0,
    (state.pending > 0) implies (state.refs == 1),
    Set("Idle", "Detached", "Suspended", "Faulted").contains(state.phase) implies quiet,
  }
  // The environment must eventually deliver continuously enabled retirements,
  // PM release, and drain acknowledgements. Unplug can supersede any drain.
  temporal fairDrain = and {
    retire.weakFair(state), releasePower.weakFair(state), drained.weakFair(state)
  }
  temporal canAdvance = always(step.enabled())
  temporal drainProgress = fairDrain implies and {
    draining leadsTo not(draining),
    (state.phase == "Disconnecting") leadsTo (state.phase == "Detached"),
    (state.phase == "Recovering") leadsTo Set("Idle", "Suspended", "Detached").contains(state.phase),
    (state.phase == "Suspending") leadsTo Set("Suspended", "Detached").contains(state.phase),
  }
}

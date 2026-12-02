module telemetry_publication {
  // Two independently updated counters, one serialized publisher, one reader.
  // Epoch and value tags are the oracle; these are not proposed wire fields.
  type Sample = { epoch: int, count: int }
  type Page = { rx: Sample, tx: Sample, detached: bool }
  pure def zero(epoch: int): Sample = { epoch: epoch, count: 0 }
  pure val empty = { rx: zero(0), tx: zero(0), detached: false }
  var s: {
    rx: Sample, tx: Sample, page: Page, committed: Page,
    phase: str, version: int, ack: int,
    reader: str, readVersion: int, observed: Page, bad: bool,
    life: str, held: bool, resident: bool, finalPage: Page, replacement: Page
  }
  // Even versions are stable. Limit ordinary/reset publications to three;
  // reserve one further publication for the final snapshot. No version wrap.
  action init = s' = {
    rx: zero(0), tx: zero(0), page: empty, committed: empty,
    phase: "idle", version: 0, ack: 0, reader: "idle", readVersion: 0, observed: empty, bad: false,
    life: "online", held: true, resident: true, finalPage: empty, replacement: empty
  }
  action rx = all { s.life == "online", s.rx.count == 0, s' = s.with("rx", s.rx.with("count", 1)) }
  action tx = all { s.life == "online", s.tx.count == 0, s' = s.with("tx", s.tx.with("count", 1)) }
  action publish = all {
    s.life == "online", s.phase == "idle", s.version < 6,
    s' = { ...s, phase: "writeRx", version: s.version + 1 }
  }
  action reset = all {
    s.life == "online", s.phase == "idle", s.version < 6, s.ack == 0,
    s' = { ...s, phase: "resetTx", rx: zero(1) }
  }
  action resetTx = all {
    s.phase == "resetTx",
    s' = { ...s, phase: "writeRx", tx: zero(1), version: s.version + 1 }
  }
  action writeRx = all {
    s.phase == "writeRx", s' = { ...s, page: s.page.with("rx", s.rx), phase: "writeTx" }
  }
  action writeTx = all {
    s.phase == "writeTx", s' = { ...s, page: s.page.with("tx", s.tx), phase: "writeStatus" }
  }
  action writeStatus = all {
    s.phase == "writeStatus",
    s' = { ...s, page: s.page.with("detached", s.life == "publishingFinal"), phase: "commit" }
  }
  action commit = all {
    s.phase == "commit",
    s' = { ...s, committed: s.page, version: s.version + 1,
           phase: if (s.ack != s.page.rx.epoch) "acknowledge" else "idle",
           life: if (s.page.detached) "final" else s.life,
           finalPage: if (s.page.detached) s.page else s.finalPage }
  }
  action acknowledge = all {
    s.phase == "acknowledge", s' = { ...s, ack: s.committed.rx.epoch, phase: "idle" }
  }
  // Unplug may arrive in any writer/reader stage. Drain the active publication
  // before beginning the last one. Only the publisher can mark the page final.
  action unplug = all { s.life == "online", s' = s.with("life", "draining") }
  action publishFinal = all {
    s.life == "draining", s.phase == "idle",
    s' = { ...s, life: "publishingFinal", phase: "writeRx", version: s.version + 1 }
  }
  action teardown = all {
    s.life == "final", s' = { ...s, life: "offline", resident: s.held }
  }
  // A mapping holds an attachment-specific reference. Model one old mapping
  // and a second independent page that can publish after replug.
  action unmap = all {
    s.held, s.reader == "idle",
    s' = { ...s, held: false, resident: not(Set("offline", "replugged").contains(s.life)) }
  }
  action mapOld = all { not(s.held), s.life == "online", s' = s.with("held", true) }
  action replug = all { s.life == "offline", s' = { ...s, life: "replugged", replacement: empty } }
  action updateNew = all {
    s.life == "replugged", s.replacement.tx.count == 0,
    s' = s.with("replacement", s.replacement.with("tx", { epoch: 0, count: 1 }))
  }
  action beginRead = all {
    s.held, s.reader == "idle", s.version % 2 == 0,
    s' = { ...s, readVersion: s.version, reader: "rx" }
  }
  action readRx = all {
    s.reader == "rx", s' = { ...s, observed: s.observed.with("rx", s.page.rx), reader: "tx" }
  }
  action readTx = all {
    s.reader == "tx", s' = { ...s, observed: s.observed.with("tx", s.page.tx), reader: "status" }
  }
  action readStatus = all {
    s.reader == "status",
    s' = { ...s, observed: s.observed.with("detached", s.page.detached), reader: "validate" }
  }
  action endRead = all {
    s.reader == "validate",
    val accepted = s.version == s.readVersion
    s' = { ...s, reader: "idle", readVersion: 0, observed: empty,
           bad: s.bad or (accepted and s.observed != s.committed) }
  }
  action step = any { rx, tx, publish, reset, resetTx, writeRx, writeTx, writeStatus, commit, acknowledge,
                      beginRead, readRx, readTx, readStatus, endRead,
                      unplug, publishFinal, teardown, unmap, mapOld, replug, updateNew,
                      all { s.life == "replugged", not(s.held), s' = s } }
  val coherent = and {
    not(s.bad), s.committed.rx.epoch == s.committed.tx.epoch,
    s.ack <= s.committed.rx.epoch,
    (s.ack != s.committed.rx.epoch) implies (s.phase == "acknowledge"),
    (s.version % 2 == 0) implies (s.page == s.committed),
    s.held implies s.resident,
    Set("final", "offline", "replugged").contains(s.life) implies
      (s.page.detached and s.page == s.finalPage),
    Set("offline", "replugged").contains(s.life) implies (s.resident == s.held),
    (s.life == "replugged") implies (not(s.replacement.detached) and s.replacement.rx.epoch == 0),
  }
  // Given time on the publisher, a reset or disconnect already in progress
  // finishes even if a mapped reader keeps retrying.
  action advance = any { resetTx, writeRx, writeTx, writeStatus, commit, acknowledge, publishFinal, teardown }
  temporal progress = advance.weakFair(s) implies and {
    (s.life == "draining") leadsTo Set("offline", "replugged").contains(s.life),
    (s.rx.epoch != s.ack) leadsTo (s.ack == 1),
  }
}

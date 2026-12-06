# ADR-007 — Native ALSA PCM and PipeWire Pro Audio profiles

**Accepted; historical application targets superseded by [ADR-014](ADR-014-solo-first-delivery.md).** ALSA/PipeWire integration and effective-state recovery remain. [Source history](../architecture.md#sources-and-precedence).

Expose `hw:ScarlettRS,0` as an mmap-capable ALSA device for PipeWire. Coordinate hardware controls, clock rate, quantum and channel routing from one profile operation. Rocksmith needs an isolated dry mono guitar at 48 kHz; Guitar Rig needs simultaneous guitar/mic duplex at 96 kHz.

Exclusive JACK setup would exclude normal desktop workflows. Manual independent switches make partial configuration and channel mistakes easy. The integrated design depends on PipeWire’s effective state, not merely a successful request to set metadata.

**Gate:** [APP-01/03](../specs/SPEC-003-studio-workflows.md); inject a partial switch failure, verify readback/recovery, then test all three profiles live. Restore reversible settings when a switch fails; do not include irreversible setup in rollback.

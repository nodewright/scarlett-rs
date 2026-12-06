# ADR-008 — Native GPUI surface and a scriptable Rust CLI

**Accepted** · [Source history](../architecture.md#sources-and-precedence)

Use `scarlettctl` for headless control/JSON and `scarlett-ui` for KDE/Wayland. Share control semantics and the protocol crate; isolate pitch estimation in `tuner-dsp`. Use GPUI entities for device state, actions for shortcuts and custom GPU rendering for the strobe and histogram. Pin GPUI revisions.

egui and iced were considered for the native surface; GPUI was chosen for its state, actions, GPU drawing and test context. A webview adds an unwanted runtime. Framework churn and a Vulkan-capable desktop are costs; the CLI must remain usable without the GUI.

**Gate:** [APP-02/04/05](../specs/SPEC-003-studio-workflows.md); check capability-driven controls with GPUI tests, CLI parity, real rendering load and the post-lock tuner target.


---
name: cef-rs-browser
description: Specialized engineering for a native Rust browser using cef-rs, Chromium Embedded Framework and Windows. Use for CEF integration, browser lifecycle, subprocesses, native windows, rendering, networking, memory management, tab suspension, Chromium security and performance. Do not use Servo or WebView APIs.
---

# CEF Rust Browser Engineering

## Project architecture

- Application language: Rust.
- Browser engine: Chromium through CEF.
- Rust integration: cef-rs.
- Target platform: Windows 10/11 x64 initially.
- Development host may be macOS ARM64.
- This is a standalone browser, not a website or a WebView wrapper.

## Mandatory rules

1. Use cef-rs APIs and the exact CEF version used by the project.
2. Never assume that Servo, Tauri WebView or raw Chromium APIs are interchangeable with CEF.
3. Check official CEF and cef-rs documentation before implementing unfamiliar APIs.
4. Never invent function names, callbacks, interfaces or CEF configuration options.
5. Keep CEF-specific code isolated behind Rust modules and abstractions.
6. Minimize unsafe code and document every necessary unsafe boundary.
7. Preserve CEF's multiprocess architecture and process isolation.
8. Do not disable sandboxing or browser security features to simplify development.
9. Handle initialization, shutdown, subprocess execution and callbacks correctly.
10. Consider Windows HWND integration, DPI, focus, resize and native message-loop requirements.

## Memory engineering

- Measure the entire browser process tree, not just the main executable.
- Separate browser, renderer, GPU and utility process memory.
- Track private working set, private bytes, GPU memory and CPU.
- Never claim memory savings without repeatable benchmarks.
- Avoid destroying renderer contexts without understanding their consequences.
- Design tab states: ACTIVE, WARM, PARKED and COLD.
- Preserve recoverable navigation state when unloading tabs.
- Never sacrifice site compatibility or security for an artificial RAM target.

## Performance workflow

1. Establish a reproducible baseline.
2. Identify the actual bottleneck.
3. Profile before optimizing.
4. Make one meaningful change at a time.
5. Benchmark against the same workload.
6. Report measured results and possible regressions.

## Implementation workflow

- Inspect the existing code before changing architecture.
- Prefer small, isolated and testable changes.
- Run cargo fmt, cargo check and relevant tests.
- Validate on Windows before considering Windows-specific behavior complete.
- Never replace working architecture without explaining the reason.

## Documentation priority

1. Official cef-rs repository and documentation.
2. Official Chromium Embedded Framework documentation.
3. Official Chromium documentation when relevant.
4. Verified project source code and examples.

If documentation is missing or ambiguous, investigate before implementing.

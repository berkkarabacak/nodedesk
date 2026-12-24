# ADR 0002: NodeDesk connects, shows and controls by itself

- Status: Accepted
- Date: 2026-12-23
- Replaces the parts of [ADR 0001](0001-technology-stack.md) about the streaming programs
- Replaced by [ADR 0003](0003-google-account.md) where it speaks of codes and of having no account

## Context

Version 1 put a window around separate programs: one that streamed the PC, one that displayed the stream, and a private network with its own account. A phone needed two more apps. Setting this up took many steps, showed the names of products that people had not asked for, and failed in ways NodeDesk could not explain. With a closed laptop lid the streaming program found no screen at all.

The owner's rule for version 2: install NodeDesk on both devices, open it, type one code. Nothing else.

## Decision

NodeDesk has its own engine in Rust, shared by all its apps ([`crates/`](../../crates/)):

- **Link:** a QUIC library that connects devices by public key, directly where possible. No account. Devices are added with a short code.
- **Screen and sound:** the capture and encoding functions of Windows, including the one that keeps working with a closed lid.
- **Phone app:** Kotlin for pages and touch, the same Rust code below it, the phone's own video decoder.

## Consequences

- One setup file and one phone app. No service, no driver, no administrator rights, no open port.
- Without administrator rights NodeDesk cannot show the lock screen or permission questions. A later version can offer an optional background part for that. Since 2.0.0-preview.6 there is a small optional one for programs that run as administrator, `crates/admin`. It does not reach the lock screen.
- Finding devices and forwarding depend on public servers of the library's makers. They can be replaced by own servers in one place (`crates/link`).
- NodeDesk is now responsible for things that the separate programs did before: speed control, colours, input, sound.

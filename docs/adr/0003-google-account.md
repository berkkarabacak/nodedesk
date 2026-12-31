# ADR 0003: Devices belong together through the Google account

- Status: Accepted
- Date: 2026-12-23
- Replaces the parts of [ADR 0002](0002-own-engine.md) about codes and about having no account

## Context

In the first builds of version 2 a PC showed a code, and the phone or the other PC had to type it. The owner tried it and decided: nobody reads or types a code. People sign in with their Google account on every device, and all devices of the account see, control and manage each other.

NodeDesk has no server, and a free project should not have to run one that everybody depends on.

## Decision

- People sign in with Google. NodeDesk asks for one permission, `drive.appdata`: a hidden folder of its own in the Google Drive of the person.
- The list of devices is in this folder, one empty file for each device ([`crates/account`](../../crates/account/src/lib.rs)). There is no server of NodeDesk.
- Since 2.16.0 the settings that are the same on all devices are in one more file there, for the same reasons ([shared settings](../one-app.md#shared-settings)).
- A PC lets in exactly the ids that are in the list. The connection itself does not change: encrypted from device to device, and Google is not part of it.
- There is no second way in, also not for people without a Google account.

## Consequences

- Nothing to type, and a new device appears on all others by itself.
- The Google account is the key to the PCs. [Security](../security.md) says so plainly.
- Helping somebody who uses another account is not possible any more. It would need an invitation between two accounts.
- NodeDesk is registered with Google as a project ([how](../releases.md#the-project-at-google)). If Google blocks the project, nobody can sign in, but devices that are signed in keep connecting with the last list.
- The phone app contains libraries of Google that are not free software. A phone without the services of Google cannot sign in.

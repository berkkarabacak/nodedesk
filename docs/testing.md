# Testing NodeDesk

## What the Windows preview has passed

The results below refer to 1.5.0-preview.1 and its integration checks. The current branch can include additional tests.

| Check | Evidence | Coverage |
| --- | --- | --- |
| App and installer | [Windows build](https://github.com/berkkarabacak/nodedesk/actions/runs/50943548248) | 28 UI tests, 78 Rust tests, clean EXE installation, app launch, host opt-in and embedded MSI |
| Private connection setup | [Disposable Windows test](https://github.com/berkkarabacak/nodedesk/actions/runs/50944436506) | Tailscale install and sign-in URL, local Sunshine setup, Moonlight pairing, desktop launch, disconnect, reconnect and revocation |
| One-time support | [Relay and browser test](https://github.com/berkkarabacak/nodedesk/actions/runs/50943758158) | Two clients, encrypted test data, consent, synthetic video, simulated native input and disconnect |
| Public download | [Published website check](https://github.com/berkkarabacak/nodedesk/actions/runs/50945496040) | Three setup paths, 390 px and 1366 px layouts, installer checksum and relay health |

The desktop integration test runs the real controller and host on **one Windows machine** over loopback. It does not authenticate a personal account or test two different networks. The runner lacked an audio device. The relay test uses a mock input bridge. Neither test establishes physical laptop reliability.

## Two-PC check

Use two Windows x64 computers you control. Keep local access to the host during the test.

1. Install the same [Windows preview](https://github.com/berkkarabacak/nodedesk/releases/tag/v1.5.0-preview.1) on both. Sign in with the same Tailscale account. Verify that sign-in alone does not grant desktop control.
2. On the host, allow access and enable hosting. On the controller, pair with the host and enter the PIN on the host.
3. Put the controller on a different network, such as a phone hotspot. Connect, open a blank document on the host, type a short test line and check the pointer and live video.
4. Disconnect, reopen NodeDesk and reconnect from the saved list. Verify that you can work without another PIN.
5. For a laptop, plug it in and set the Windows plugged-in lid action to **Do nothing**. In NodeDesk, open **Laptop and sign-out settings**. If you choose idle sleep prevention, keep NodeDesk open. Try closing and reopening the lid. Some hardware needs an optional virtual display driver.
6. If you need access after restart, review the Tailscale **Keep connected** option. Restart the host and record when video and input become available. Verify the behavior at Windows sign-out separately.
7. Test revocation only on a host where removing **every** Sunshine pairing is acceptable. Revoke all pairings and confirm the previous controller cannot resume without approval. Pair again if needed.

## Reporting problems

Record the build, both Windows versions, display and GPU models, the failing step and whether the same action works locally. Remove account names, addresses, tokens, PINs and screenshots of private content before [filing a bug](https://github.com/berkkarabacak/nodedesk/issues/new/choose). Report security issues [privately](../SECURITY.md).

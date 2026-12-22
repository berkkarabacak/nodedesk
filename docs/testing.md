# Testing NodeDesk

## What the Windows preview has passed

### 1.8.0-preview.1

| Check | Evidence | Coverage |
| --- | --- | --- |
| Packaged application | [Installer check](https://github.com/berkkarabacak/nodedesk/actions/runs/51130980352) | Installed the EXE on a clean Windows VM, ran recognition on the installed files, launched NodeDesk and checked that the voice process stayed off at startup. |
| Windows app | [Desktop tests](https://github.com/berkkarabacak/nodedesk/actions/runs/51130980408) | 44 interface tests and 91 Windows Rust tests. Covers explicit start and stop, navigation away from the panel, microphone state, worker lifetime and rejecting invalid status messages. |
| Windows integration | [Disposable Windows runner](https://github.com/berkkarabacak/nodedesk/actions/runs/51130980296) | Six separate checks for the existing remote desktop, sharing and host setup features |
| Local recognition | [Vosk and Windows speech synthesis](https://github.com/berkkarabacak/nodedesk/actions/runs/51130542067) | All five synthetic commands and one note recognized. The helper also checks model vocabulary, confidence filtering, unsafe labels, pause, cancellation and saving with an in-memory test target. |
| Command vocabulary | [Full vocabulary run](https://github.com/berkkarabacak/nodedesk/actions/runs/51132169767) | One synthetic Windows voice produced an exact match for all 35 accepted phrases in isolation. This does not measure recognition rates for real speakers. |
| Continuous session | [Simulated headset](https://github.com/berkkarabacak/nodedesk/actions/runs/51132828040) · [Windows fixture](https://github.com/berkkarabacak/nodedesk/blob/1b93b8051a90cd038bde960954c7a812a67756fa/installer/Headset.cs) | The test piped synthetic speech into the helper and directed playback to a null device. It paused, resumed, dictated and cancelled a note. Windows UI Automation found Home, excluded Delete, and activated Home only after confirmation. Spoken stop ended the process. Test instrumentation logged only synthetic input and fixture prompts and is absent from the installer. |
| Site preview | [Browser checks](https://github.com/berkkarabacak/nodedesk/actions/runs/51131877342) | Direct voice setup URL, guide switching, Windows download paths and page width at 390 and 1366 pixels |

### Voice checks on actual hardware

These steps require a live microphone and headphones. They remain unverified in the automated runs. Use non-sensitive test content.

1. On a clean Windows x64 PC, install the preview. Check the mic is off at startup. Disconnect from the internet and press **Ctrl+Alt+F9** in NodeDesk. Listen for the greeting and check the **Stop mic** indicator.
2. Say “Computer open files”, then “Computer list windows”. Choose the number for a known test window. Check “Computer where am I” and “Computer read selection” on a short selection of ordinary text in a compatible editor.
3. Say “Computer list controls”. Choose a navigation item and cancel, then verify that a second choice expires after ten seconds. Try again with a fresh choice and say “Computer confirm” after the prompt.
4. Dictate “open calculator” as a note. Check that no app is launched. Cancel, then try another sentence and save it. Verify the text under Documents → NodeDesk Notes.
5. Pause and check that unrelated commands are ignored. Resume, then stop by voice. Restart and check **Ctrl+Alt+F9** during a spoken answer. Verify that the indicator disappears and the Windows microphone is released each time.
6. Repeat with **Use my microphone** in a native RDP session and run NodeDesk on the remote PC. Confirm that only the remote desktop is controlled and feedback reaches the local headset. Disconnect, reconnect and confirm voice control is off.

### 1.7.0-preview.1

| Check | Evidence | Coverage |
| --- | --- | --- |
| App and installer | [Windows build](https://github.com/berkkarabacak/nodedesk/actions/runs/51050801172) | 38 interface tests, 89 Rust tests, clean EXE installation and application launch |
| Windows integration | [Six checks on a Windows VM](https://github.com/berkkarabacak/nodedesk/actions/runs/51050801115) | Native Remote Desktop profile editor launch, clipboard exchange, audio fallback protection, private network setup, pairing, reconnect and revocation |
| Native redirection settings | [Windows editor test](https://github.com/berkkarabacak/nodedesk/actions/runs/51052351418/job/157627373653) · [Test code](https://github.com/berkkarabacak/nodedesk/blob/3c2b571957374e85eadf4c409abcd64ca0a62fec/installer/windows/check-rdp-editor.ps1) | Loaded a profile made by the production writer into mstsc /edit and verified the private address, Clipboard and Record from this computer settings in the native UI. |
| Connection screens | [Preview tests](https://github.com/berkkarabacak/nodedesk/actions/runs/51052351418/job/157627373799) | Account and direct connection launch with simulated desktop responses at 720 and 860 pixels. Setup guides and download links at 390 and 1366 pixels. |

The editor check uses the local Windows client without connecting to a host. A [two-PC test with a real microphone](#native-windows-remote-desktop-check) is still needed.

### 1.6.0-preview.1

| Check | Evidence | Coverage |
| --- | --- | --- |
| Desktop | [Automated checks](https://github.com/berkkarabacak/nodedesk/actions/runs/51010110876) | 33 interface tests, 87 Windows Rust tests, including approval, expiration of old grants, packet direction, transfer limits and mixed text and voice |
| Windows integration | [Five checks on a Windows VM](https://github.com/berkkarabacak/nodedesk/actions/runs/51010110897) | Windows clipboard round trip over encrypted loopback TCP, private format exclusion, no initial copy or echo, no speaker fallback without a cable, host setup, pairing, reconnect, revocation and Tailscale sign-in prompt |
| Simulated audio | [Synthetic endpoints](https://github.com/berkkarabacak/nodedesk/actions/runs/51010862008) · [Test code](https://github.com/berkkarabacak/nodedesk/tree/bb812760b179dcde4be462a080507b8e759031c9/qa/audio) | Production audio adapter and encrypted transport using simulated WinMM callbacks on Linux. Checks 150 synthetic frames, partial buffers, concurrent reverse text, device changes and cleanup. |
| Screens | [Browser checks](https://github.com/berkkarabacak/nodedesk/actions/runs/51010442948) | Both roles at 720 and 860 pixels with simulated desktop responses. Proposed download links and FAQs at 390 and 1366 pixels. |
| Windows setup | [Installer test](https://github.com/berkkarabacak/nodedesk/actions/runs/51010110777) | Clean installation, application launch, bundled controller files, host opt-in and embedded MSI |

The automated tests use one Windows VM at a time. They do not prove that sound will reach a call app through a physical microphone and VB-CABLE. The [two-PC test](#two-pc-check) and [sharing checks](#clipboard-and-microphone-checks) remain manual.

### 1.5.0-preview.1

| Check | Evidence | Coverage |
| --- | --- | --- |
| App and installer | [Windows build](https://github.com/berkkarabacak/nodedesk/actions/runs/50943548248) | 28 UI tests, 78 Rust tests, clean EXE installation, app launch, host opt-in and embedded MSI |
| Private connection setup | [Disposable Windows test](https://github.com/berkkarabacak/nodedesk/actions/runs/50944436506) | Tailscale install and sign-in URL, local Sunshine setup, Moonlight pairing, desktop launch, disconnect, reconnect and revocation |
| One-time support | [Relay and browser test](https://github.com/berkkarabacak/nodedesk/actions/runs/50943758158) | Two clients, encrypted test data, consent, synthetic video, simulated native input and disconnect |
| Public download | [Published website check](https://github.com/berkkarabacak/nodedesk/actions/runs/50945496040) | Three setup paths, 390 px and 1366 px layouts, installer checksum and relay health |

The desktop integration test runs the real controller and host on **one Windows machine** over loopback. It does not authenticate a personal account or test two different networks. The runner lacked an audio device. The relay test uses a mock input bridge. Neither test establishes physical laptop reliability.

## Native Windows Remote Desktop check

Use a local Windows PC with the [1.8 preview](https://github.com/berkkarabacak/nodedesk/releases/tag/v1.8.0-preview.1) and a reachable Windows Pro, Enterprise, Education or Server PC that you control. Enable **Remote Desktop** on that host. Keep the PCs on a trusted LAN. This test needs no NodeDesk installation on the host.

1. Open **Windows Remote Desktop** on the first screen without signing in to Tailscale. Enter the private address and confirm **Use my microphone** and **Share clipboard** are both off. Choose **Remember this PC** only if you want to test saved addresses.
2. Connect with just **Use my microphone** selected. Verify the destination in the Windows prompt. Confirm microphone access and sign in to Windows. Check the recording meter in a remote call app while speaking and confirm clipboard access is off.
3. Close the Windows session window, return to NodeDesk and verify neither permission is retained. Repeat with just **Share clipboard**, using harmless text in each direction and checking that the microphone is unavailable. Test both together.
4. Deny a requested resource at the Windows prompt and confirm it stays unavailable. If a policy blocks redirection, respect that policy. Verify that neither NodeDesk host setup nor a third-party driver installer appears.
5. For an existing private account, select an online peer without a Sunshine pairing. Confirm the Windows connection uses the intended private IP and Windows sign-in. Test address removal and an offline host.

## Two-PC check

Use two Windows x64 computers you control. Keep local access to the host during the test.

1. Install the same [Windows preview](https://github.com/berkkarabacak/nodedesk/releases/tag/v1.8.0-preview.1) on both. Sign in with the same Tailscale account. Verify that sign-in alone does not grant desktop control.
2. On the host, allow access and enable hosting. On the controller, pair with the host and enter the PIN on the host.
3. Put the controller on a different network, such as a phone hotspot. Connect, open a blank document on the host, type a short test line and check the pointer and live video.
4. Disconnect, reopen NodeDesk and reconnect from the saved list. Verify that you can work without another PIN.
5. For a laptop, plug it in and set the Windows plugged-in lid action to **Do nothing**. In NodeDesk, open **Laptop and sign-out settings**. If you choose idle sleep prevention, keep NodeDesk open. Try closing and reopening the lid. Some hardware needs an optional virtual display driver.
6. If you need access after restart, review the Tailscale **Keep connected** option. Restart the host and record when video and input become available. Verify the behavior at Windows sign-out separately.
7. Test revocation only on a host where removing **every** Sunshine pairing is acceptable. Revoke all pairings and confirm the previous controller cannot resume without approval. Pair again if needed.

## Clipboard and microphone checks

These are manual checks, outside the preview results above. Use the same build with sharing controls on both PCs. Connect to a saved Windows host through **My computers** on the same Tailscale account. Use disposable text and turn off other clipboard sync tools for the test.

1. **Consent.** Confirm both options start unchecked. Select **Sync text both ways** and choose **Start sharing**. Check that the controller listens on TCP 47804 only on its Tailscale IP while awaiting a connection. On the host, select the controller and choose **Review request**. Verify the requested features and six digits on both PCs. Cancel once and let another request expire after two minutes. Neither should transfer content.
2. **Text only.** Copy different text on each PC before approval. Request again, confirm matching digits and choose **Allow** on the host. Verify both clipboards retain their previous contents. Copy fresh text such as `İstanbul ✓` and paste on the other PC, then reverse direction. Check that an image, a file and text over 60 KiB in UTF-8 each leave the receiving clipboard unchanged. No microphone or driver should be needed.
3. **Microphone only.** With no cable on the host, verify a microphone request blocks **Allow**. Cancel. For the remaining Moonlight audio checks use a separate host that already has VB-CABLE. For a driver-free call use the [native RDP check](#native-windows-remote-desktop-check). Select **CABLE Output** in the host call app. Request **Send my microphone**. Check that the input meter responds to the controller’s default microphone only after approval. Confirm copied text stays local and the host microphone is never sent back.
4. **Both features.** Approve both together and copy text while speaking. Check the sharing indicators on both PCs. Try **Stop sharing** from each side in separate sessions, then disconnect during sharing. Verify both transfers end, the listener closes and reconnecting requires new approval. In a long session, check that sharing ends after four hours.

## Reporting problems

Record the build, both Windows versions, display and GPU models, the failing step and whether the same action works locally. Remove account names, addresses, tokens, PINs and screenshots of private content before [filing a bug](https://github.com/berkkarabacak/nodedesk/issues/new/choose). Report security issues [privately](../SECURITY.md).

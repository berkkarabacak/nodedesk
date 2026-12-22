Download **NodeDesk-Setup-x64.exe** on both Windows x64 computers. This is an unsigned preview.

### My computers

1. Open NodeDesk and choose **Install Tailscale & sign in**. Approve Windows setup and sign in through your browser. Use the same personal Tailscale account on both PCs. NodeDesk uses the official vendor download for this optional component and verifies its checksum. Internet access is required. [Tailscale terms](https://tailscale.com/terms) apply.
2. On the computer you want to control, choose **Allow access → Enable hosting** and approve Sunshine setup. This service remains installed and paired clients can reconnect even if you close NodeDesk.
3. On your other computer select **Pair**. Enter the four digits on the host and press **Approve pairing**. Close the Moonlight result dialog, then choose **Connect**. Next time just choose **Connect**.
4. Keep the host powered, online and awake with an active display. For a closed lid, configure Windows lid power options and check the laptop settings in NodeDesk. Some machines require a virtual display driver. Test before leaving home.

Your list shows Windows devices on your Tailscale account, including PCs still needing host setup. A saved entry remembers a successful pairing. It cannot override host revocation. Use **Revoke all pairings on this PC** to remove all Sunshine clients including LAN clients. With an existing Sunshine account, use its local dashboard. Signing out of Tailscale or removing NodeDesk does not revoke Sunshine certificates. Uninstall Sunshine and Tailscale separately in Windows if no longer needed.

This preview still needs physical testing across two laptops, including closed-lid display and reconnect after reboot. NodeDesk is open source. The Tailscale account and network are an external service.

### New in 1.6 · Session sharing

Install this version on both PCs. While connected in **My computers**, choose **Sync text both ways** or **Send my microphone**, then **Start sharing**. Open NodeDesk on the remote desktop, choose the requesting PC and **Review request**. Compare the six digits on both computers and choose **Allow** only if they match.

- Newly copied plain text (up to 60 KiB) replaces the other clipboard, including ordinary text that contains passwords. Avoid copying secrets while sharing. Images and files stay local.
- To use your local default microphone in remote apps, install [VB-CABLE](https://vb-audio.com/Cable/) once on the remote PC and restart Windows. Leave the device names unchanged, select **CABLE Output** as the microphone in the remote call app and keep your usual speakers. The optional driver is separate. Text sharing needs no audio driver.
- Use **Stop sharing** on either PC. Sharing also ends on disconnect or after four hours. Requests expire in two minutes. These options apply only to personal Windows sessions. Check the [two-PC test guide](https://github.com/berkkarabacak/nodedesk/blob/main/docs/testing.md) before relying on them.

### Help someone over the internet

1. Open **Internet support** on both computers. No VPN, port forwarding, hosted desktop service or agent password is required. The default relay is experimental and can go offline. Both people can use the same self-hosted HTTPS relay under **Relay settings**.
2. The person getting help chooses **Create one-time code**. Send the code privately to a trusted helper who enters it and selects **Connect**. Invitations expire after five minutes.
3. Compare the six digits on a separate call. Only if they match, choose **Share view only** or **Allow remote control** and select what to share. Control requires one active monitor, the entire screen and a Windows confirmation. The helper can open apps and change files as you.
4. Use **Stop sharing** to disconnect or **Ctrl+Shift+F11** to revoke control. Sessions are limited to one hour. Each new session needs fresh consent.

Internet support requires an awake, signed-in PC with a working display. No audio, login screen, elevated prompts or unattended internet access. The encrypted protocol has not had an independent security review. Physical two-PC testing is still needed. The relay handles connection metadata and traffic volume.

### Advanced LAN

The same installer includes Moonlight 6.2.0, Sunshine v2026.914.233613 and WebView2. Installing the separate Sunshine service is optional for private-network hosting. Sunshine pairing persists. Keep the optional agent access code private. Agent file and terminal data lack transport encryption and must stay on a trusted network. Uninstalling NodeDesk leaves Sunshine installed. Revoke paired clients in Sunshine and remove it from Windows Installed apps when no longer needed.

[Setup guide](https://berkkarabacak.github.io/nodedesk/#setup) · [Relay package](https://github.com/berkkarabacak/nodedesk/releases/tag/relay-preview-1) · [Sunshine source](https://github.com/SunshineStream/Sunshine/tree/v2026.914.233613) · [Moonlight source](https://github.com/moonlight-stream/moonlight-qt/tree/v6.2.0)

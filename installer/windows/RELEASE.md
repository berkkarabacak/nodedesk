Download **NodeDesk-Setup-x64.exe** on both Windows x64 computers. This is an unsigned preview.

### Help someone over the internet

1. Open **Internet support** on both computers. No VPN, port forwarding, hosted desktop service or agent password is required. The default relay is experimental and can go offline. Both people can use the same self-hosted HTTPS relay under **Relay settings**.
2. The person getting help chooses **Create one-time code**. Send the code privately to a trusted helper who enters it and selects **Connect**. Invitations expire after five minutes.
3. Compare the six digits on a separate call. Only if they match, choose **Share view only** or **Allow remote control** and select what to share. Control requires one active monitor, the entire screen and a Windows confirmation. The helper can open apps and change files as you.
4. Use **Stop sharing** to disconnect or **Ctrl+Shift+F11** to revoke control. Sessions are limited to one hour. Each new session needs fresh consent.

Internet support requires an awake, signed-in PC with a working display. No audio, login screen, elevated prompts or unattended internet access. The encrypted protocol has not had an independent security review. Physical two-PC testing is still needed. The relay handles connection metadata and traffic volume.

### Saved computers on a private network

The same installer includes Moonlight 6.2.0, Sunshine v2026.914.233613 and WebView2. Installing the separate Sunshine service is optional for private-network hosting. Sunshine pairing persists. Keep the optional agent access code private. Agent file and terminal data lack transport encryption and must stay on a trusted network. Uninstalling NodeDesk leaves Sunshine installed. Revoke paired clients in Sunshine and remove it from Windows Installed apps when no longer needed.

[Setup guide](https://berkkarabacak.github.io/nodedesk/#setup) · [Relay package](https://github.com/berkkarabacak/nodedesk/releases/tag/relay-preview-1) · [Sunshine source](https://github.com/SunshineStream/Sunshine/tree/v2026.914.233613) · [Moonlight source](https://github.com/moonlight-stream/moonlight-qt/tree/v6.2.0)

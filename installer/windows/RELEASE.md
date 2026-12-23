Download **NodeDesk-Setup-x64.exe** on your local Windows x64 computer. This is an unsigned preview.

### New in 1.9 · Automatic updates

NodeDesk now keeps itself up to date. It downloads new versions in the background, checks their signature and installs them when you close NodeDesk or step away. An open session always comes first. PCs with 1.8 or older need this version installed by hand once. Each update currently downloads about 425 MB.

### Hands-free voice control

Install this one EXE on the Windows laptop you want to control. Set your headset as the default microphone and playback device. On **My computers**, press **Ctrl+Alt+F9** or choose **Start voice control**. Wait for the spoken greeting, then try **“Computer help”**, **“Computer list windows”** and **“Computer switch one”**. Say **“Stop listening”** to release the mic. Pause keeps it on for resume.

- English commands and short notes use the included Vosk model. No API key, cloud speech service or extra voice software is needed. Windows provides speech playback.
- Hear selected text or find supported navigation controls. Confirm a choice with “Computer confirm”. App accessibility support varies. This preview understands fixed commands, with no screen vision or general-purpose task planning.
- For a remote PC, first connect with RDP microphone redirection and audio playback on your computer. Run NodeDesk **inside the remote Windows session** and start voice there.
- Use headphones. Others nearby can speak commands. Documents may be synced by Windows if you save a note. Live microphone and two-PC tests are still needed.

### Windows Remote Desktop

Use your microphone and clipboard with the built-in Windows client. This mode needs no NodeDesk installation on the remote PC, no audio driver and no extra network software on a reachable private network.

1. On the remote PC, enable **Settings → System → Remote Desktop** if needed. Windows Pro, Enterprise, Education and Server can host. Windows Home can connect as a client. Use an account authorized for Remote Desktop.
2. On the first screen of NodeDesk, open **Windows Remote Desktop**. Enter the computer name or private IPv4 address, or choose an online PC from your existing Tailscale account. Use a trusted network. Never forward port 3389 on your router.
3. Choose **Use my microphone** and/or **Share clipboard**. Select **Open Remote Desktop**. Verify the destination in Windows, approve only the requested resources and sign in. Windows policies can restrict sharing. The clipboard can include existing contents and files.
4. Windows controls this session and may lock the physical screen. Close the Remote Desktop window to disconnect. RDP and screen sharing are separate connections.

This version has not yet been tested on two physical PCs with a live call.

### My computers with screen streaming

Install the same EXE on both PCs for this mode.

1. Open NodeDesk and choose **Install Tailscale & sign in**. Approve Windows setup and sign in through your browser. Use the same personal Tailscale account on both PCs. NodeDesk uses the official vendor download for this optional component and verifies its checksum. Internet access is required. [Tailscale terms](https://tailscale.com/terms) apply.
2. On the computer you want to control, choose **Allow access → Enable hosting** and approve Sunshine setup. This service remains installed and paired clients can reconnect even if you close NodeDesk.
3. On your other computer select **Pair**. Enter the four digits on the host and press **Approve pairing**. Close the Moonlight result dialog, then choose **Connect**. Next time just choose **Connect**.
4. Keep the host powered, online and awake with an active display. For a closed lid, configure Windows lid power options and check the laptop settings in NodeDesk. Some machines require a virtual display driver. Test before leaving home.

Your list shows Windows devices on your Tailscale account, including PCs still needing host setup. A saved entry remembers a successful pairing. It cannot override host revocation. Use **Revoke all pairings on this PC** to remove all Sunshine clients including LAN clients. With an existing Sunshine account, use its local dashboard. Signing out of Tailscale or removing NodeDesk does not revoke Sunshine certificates. Uninstall Sunshine and Tailscale separately in Windows if no longer needed.

This preview still needs physical testing across two laptops, including closed-lid display and reconnect after reboot. NodeDesk is open source. The Tailscale account and network are an external service.

### Optional sharing in a Moonlight stream

For the existing **My computers** stream, **Sync text both ways** works without a driver. Use **Start sharing**, open NodeDesk on the remote desktop, choose the requesting PC and **Review request**. Compare the six digits on both computers before allowing. Only newly copied plain text (up to 60 KiB) is shared. The stream can send audio to an existing VB-CABLE endpoint. For microphone access without that device, choose **Windows Remote Desktop** before connecting.

### Help someone over the internet

1. Open **Internet support** on both computers. No VPN, port forwarding, hosted desktop service or agent password is required. The default relay is experimental and can go offline. Both people can use the same self-hosted HTTPS relay under **Relay settings**.
2. The person getting help chooses **Create one-time code**. Send the code privately to a trusted helper who enters it and selects **Connect**. Invitations expire after five minutes.
3. Compare the six digits on a separate call. Only if they match, choose **Share view only** or **Allow remote control** and select what to share. Control requires one active monitor, the entire screen and a Windows confirmation. The helper can open apps and change files as you.
4. Use **Stop sharing** to disconnect or **Ctrl+Shift+F11** to revoke control. Sessions are limited to one hour. Each new session needs fresh consent.

Internet support requires an awake, signed-in PC with a working display. No audio, login screen, elevated prompts or unattended internet access. The encrypted protocol has not had an independent security review. Physical two-PC testing is still needed. The relay handles connection metadata and traffic volume.

### Advanced LAN

The same installer includes Moonlight 6.2.0, Sunshine v2026.914.233613 and WebView2. Installing the separate Sunshine service is optional for private-network hosting. Sunshine pairing persists. Keep the optional agent access code private. Agent file and terminal data lack transport encryption and must stay on a trusted network. Uninstalling NodeDesk leaves Sunshine installed. Revoke paired clients in Sunshine and remove it from Windows Installed apps when no longer needed.

[Setup guide](https://berkkarabacak.github.io/nodedesk/#setup) · [Relay package](https://github.com/berkkarabacak/nodedesk/releases/tag/relay-preview-1) · [Sunshine source](https://github.com/SunshineStream/Sunshine/tree/v2026.914.233613) · [Moonlight source](https://github.com/moonlight-stream/moonlight-qt/tree/v6.2.0)

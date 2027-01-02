<p align="center">
  <img src="apps/desktop/src-tauri/icons/128x128.png" width="72" alt="NodeDesk logo" />
</p>

<h1 align="center">NodeDesk</h1>

<p align="center">See and control your Windows PC from your phone or another PC. Free and open source.</p>

<p align="center">
  <a href="https://berkkarabacak.github.io/nodedesk/">Website</a> ·
  <a href="docs/README.md">Documentation</a> ·
  <a href="docs/security.md">Security</a>
</p>

[![CI](https://github.com/berkkarabacak/nodedesk/actions/workflows/ci.yml/badge.svg?branch=main)](https://github.com/berkkarabacak/nodedesk/actions/workflows/ci.yml)
[![License](https://img.shields.io/badge/license-GPL--3.0-blue)](LICENSE)

Install NodeDesk on the PC and on the phone. Open both. Sign in with the same Google account. That is all: no code to type, no other program, no router settings.

> Version 2 is a test release. Everybody with a Google account can sign in. Until Google has checked the name NodeDesk, its page for signing in may show `berkkarabacak.github.io` instead.

## Start

1. **On the PC** run `NodeDesk-Setup-x64.exe`, open NodeDesk and choose **Sign in with Google**. Your browser opens. Pick your account there.
2. **On the phone** install the NodeDesk app, tap **Sign in with Google** and pick the same account.
3. Your PC is in the list on the phone. Tap it, and its screen appears.

Do step 1 on every PC you want to reach. All your devices find each other by themselves, and every PC can control the others too.

Both files are on the [release page](https://github.com/berkkarabacak/nodedesk/releases). The files are not signed yet, so Windows and Android ask whether you trust it. Compare the checksum on the release page. NodeDesk needs Windows 10 (64-bit, version 2004) or later on the PC and Android 9 or later on the phone.

On the PC, NodeDesk installs new versions by itself while nobody uses it. If you do not want to wait, press **Check for updates** in the settings under **About NodeDesk**. On the phone, NodeDesk says when there is a new version: tap **Update**. Versions before 2.0.0-preview.13 cannot do that yet, so open the new file there once and install it over the old app.

## On the phone

Your phone works like the touchpad of a laptop. If you would rather tap on the picture itself, choose **Touch** in the toolbar.

| You want to | Touchpad | Touch |
| --- | --- | --- |
| Click | Move the pointer with one finger, then tap | Tap it |
| Right-click | Tap with two fingers, or press and hold | Press and hold, or tap with two fingers |
| Scroll | Drag with two fingers | Drag with one finger |
| Move a window, select text | Tap, then drag at once | Press and hold, then drag |
| Zoom | Pinch | Pinch, then move with two fingers |

The menu of a right-click opens when you lift your finger. In the settings you can change what gestures do, how fast the pointer is and much more.

- **Keyboard.** It opens by itself when you tap a field for text on the PC. One touch on its button opens or closes it. In the settings you can choose a **see-through keyboard** instead. It lies on the picture, and you decide how much you see through it.
- **Microphone.** The programs on the PC hear your phone while you see the PC, like the microphone of a laptop. Windows needs a virtual microphone for that. If the PC has none, NodeDesk sets one up with one button, and Windows asks for a yes at the PC. The first time, NodeDesk and Android ask you. A green dot shows it as long as it is on. To turn it off, also for later connections, tap the dot and choose **Turn off**.
- **Speak instead of typing.** Tap **Speak to type** and talk. NodeDesk on the PC turns it into text and types it where the cursor is. In the settings you can let your phone do that instead. The PC knows English, Spanish, Italian and Portuguese, and your phone helps out with other languages.
- **Sound check** in the toolbar shows with bars whether your voice arrives on the PC, and whether its sound arrives on the phone.
- **Buttons.** The keyboard, speaking and the microphone each have a button, below the picture or beside the round button on it. In the settings you choose which buttons are there.
- **Toolbar.** The round button opens it, and so does the last button below the picture: **Right-click** for your next tap, touchpad or touch, the screens of the PC, quality, sound, paste, **Send files**, **AI helper**, help, settings and **End connection**.

### Several PCs at the same time

Up to four PCs stay open on the phone, and you go from one to another without connecting again.

- **The button with the name of the PC** opens a card for every open PC, with a small picture of what you saw there last. Tap a card to go there. The cross ends that connection, and **Open another PC** shows your list.
- **Swipe sideways on that button** for the next PC. If there is no room for the name, a button with two windows takes its place. You can also put **Next open PC** on a gesture or a button of your own.
- **Going back to your list ends nothing.** PCs that are open have a sign there.
- **Only the PC that you see gets anything from you:** the keyboard, your voice, the microphone and what you copy. The others send no picture and no sound until you come back. Files go on.
- When you leave the app, only the PC that you saw last stays connected for up to ten minutes. The others connect again when you go there.

Text and pictures that you copy on one device can be pasted on the other. From a PC, that includes what you copied just before you connected. **Share the clipboard** in the settings turns that off.

**Nobody at the PC has to hear it.** Its loudspeakers can be off while you are connected, and you still hear its sound. On the phone, choose **Keep the PC silent** in the settings, on a PC **Sound → Silent there**. The sound is back when you leave.

**Nobody at the PC has to see it.** Its screen can be black while you are connected, and you still see everything. Choose **Black screen there** in the toolbar of the phone, or on a PC under **More**. Any key pressed at the PC shows its screen again, and it is back when you leave.

## From PC to PC

There is nothing to choose: the pointer goes straight to the place where yours is.

- **Several PCs at once.** Each PC that you open gets a tab next to the start page. Click a tab to go to that PC. The others stay connected, but only the one in front sends its picture and sound and gets your mouse, keyboard and clipboard.
- **A window for each PC, if you like.** Pull a tab out of the row, or right-click it and choose **Open in its own window**. Each PC is then in the taskbar and in Alt + Tab. In the settings you can choose that for every PC. Another click makes it a tab again, and the connection goes on all the time.
- **With the keyboard,** Ctrl + Alt + Page Up and Page Down go to the next open PC, and Ctrl + Alt + 1 to 9 to a certain one, also in full screen. You can change all of them in the settings under **Shortcuts**. The cross on a tab ends that connection.
- **Sound** in the bar is the check before a meeting. For both PCs it shows the speakers and the microphone in use, each with a bar for how loud it is now, and you can choose others. **Play a test sound** proves that you hear the other PC. **Use my microphone on** lets the programs there hear you.
- **Clipboard** in the bar shows what you can paste now: the text, the picture, or the files with small previews. It also says on which of the two PCs it was copied and when.
- **The plus beside the tabs** opens another PC that is online, without a way over your list. The house takes you back to the list.
- **More** in the bar has the size of the picture, up to 200 %. If it is larger than the window, move the pointer to an edge to see the rest. It also has the Start menu, the last window and other keys that your own Windows would take, and **Save a picture** of the other screen.

## Several devices on one PC

Up to eight of your devices can use the same PC at the same time, for example your phone and another laptop. Each one sees its own picture and can choose another screen of that PC. Nobody has to leave.

- **There is one pointer.** Everybody moves the same one, so take turns.
- **One microphone at a time.** Programs hear the device that turned its microphone on last.
- **The PC shows who is there**, at the lower edge of its window. **Disconnect** sends one device away, or all.

## Send and save files

| You want to | On the phone | On a PC |
| --- | --- | --- |
| Send files to a PC | **Send files** on the card of the PC, or in its menu. While you control it, **Send files** in the toolbar | Drop them on the name of the PC, or choose **Send files** there. While you control it, drop them on the picture |
| Send photos and files from another app | **Share** in the gallery or any other app, then **NodeDesk**, then the PC | |
| Send files to your phone | | **Send files** on the card of the phone, or drop them on its name. Then open NodeDesk on the phone |
| Get files from the PC you control | Copy them on that PC, for example with Ctrl+C. Then tap **Save** in the bar that appears | Click them there, then press **Get files** in the bar at the top. Or copy them there and paste them into a folder here |
| Send files without opening NodeDesk | | Right-click them in Windows and choose the other PC or the phone. Windows 11 shows this under **Show more options** |
| Copy and paste between two PCs | | Ctrl+C on one of them, Ctrl+V in a folder of the other one, in both directions, while you control it. Up to 2,000 files and folders at a time |

- **You do not have to connect first.** If the PC is off, the files wait and go on by themselves when it is there again. From a PC they wait up to 7 days. A phone sleeps while nobody uses it, so files for it wait until you open NodeDesk there.
- **On the phone you can leave NodeDesk while files move.** They go on, and a message tells you when they are there. If the PC is not there, the phone waits 3 minutes in the background, and goes on when you open NodeDesk again. Do not close it completely before that, or choose the files again.
- **They survive a break.** If the connection is lost or a PC restarts, they go on where they stopped. Nothing is ever replaced.
- **They are checked twice.** Each file when it arrives, and once more at the end, from the disk of the other PC. The list then says **checked**.
- **Very large files** are fine, also hundreds of GB. **Pause** them when you need the network, and **Go on** later. More than 10 GB wait for a direct way between your devices, unless you choose **Send anyway**. The fastest way is a cable or good Wi-Fi in the same network.
- **They land in the Downloads folder.** On a PC you can choose another folder in the settings.
- **Folders** go from a PC to another PC or to the phone. From the phone you can send files only.

Saving on the phone needs Android 10 or later, and getting files from a PC that you do not control needs Android 11 and version 2.5.0 on both. For the rest, both devices need version 2.0.0-preview.12 or later. Older versions take files only while you control the PC, and no folders.

## Let the AI helper do it

Say what you want done on the PC, for example "Open the newest file in Downloads". An AI does it with the mouse and the keyboard while you watch.

1. **On the PC** that you want to control, go to **Settings → AI helper** in NodeDesk. Read what can go wrong, choose an AI service, paste your own key from there and choose **Turn on the helper**. The page says where you get a key.
2. **On the phone or another PC**, connect and choose **AI helper**: on the phone in the toolbar, on a PC behind the three dots at the top. Write what you want. On the phone you can also speak.
3. **Watch it.** It is told to ask before it sends, buys, deletes or installs something. **Stop** ends the task, and the helper pauses as soon as you click or type yourself.

The AI is Claude by Anthropic, GPT by OpenAI or Gemini by Google. You pay that company for what it does: roughly 2 to 65 US cents for a task with 20 steps, depending on the model. While it works, pictures of the whole screen go there. In versions after 2.25.0 it can also be [SkyCUA](docs/skycua.md), a free AI on a computer that you rent by the second. OpenAI and Google need 2.0.0-preview.7 on the PC that does the work. It can make mistakes, and websites or mails can try to trick it, so read [what to think of](docs/security.md#the-ai-helper) before you turn it on. Both devices need version 2.0.0-preview.5 or later.

## Reach your laptop while you are away

- Leave it plugged in and signed in to Windows. NodeDesk starts with Windows and keeps running next to the clock. If you minimize its window, only that icon stays, and a click on it brings the window back.
- NodeDesk keeps the laptop awake while it is plugged in. If it would sleep when you close the lid, NodeDesk shows a button that changes this.
- If the laptop sleeps, open it in NodeDesk all the same. Your device and your other PCs then try to wake it. This works if you were connected to it before, if one of them is in the same network, and if the laptop allows it. A laptop that was shut down stays off.
- To reach it after a restart and when it is locked, open NodeDesk once on that PC and approve what Windows asks (since 2.22.0). Your devices then see the lock screen, and you type your PIN or password there. You can turn it off in the settings under **Reach this PC when it is locked**. Without it, somebody has to sign in at the PC first. [What to think of](docs/security.md#the-lock-screen)
- Without a lit screen Windows draws only a few pictures a second, and some laptops have no screen at all while the lid is closed. Since 2.25.0 NodeDesk then makes [a virtual screen](docs/virtual-screen.md), if **Reach this PC when it is locked** is on. Since 2.26.0 it has the exact shape of your phone.
- Try it once before you leave: close the lid and connect over mobile data.

If something does not work, see [Connections](docs/networking.md).

## Remove access

Open NodeDesk on any of your PCs or on the phone. **Remove** in the menu of a device signs it out and ends its connection. The switch **Allow connections to this PC** under **Settings** turns everything off at once.

Whoever gets into your Google account can add a device and control your PCs. Protect the account with two-step verification. More about this in [Security](docs/security.md).

## More tools on the PC

- **[Voice control](docs/voice.md)** lets you open programs, switch windows and take notes with a headset. It works without the internet.
- **Windows Remote Desktop** starts the program that belongs to Windows, with your microphone and clipboard if you like.

## Repository

| Path | Purpose |
| --- | --- |
| [`crates/`](crates/) | The engine: link, screen, controls, sound, shared by all apps |
| [`apps/desktop/`](apps/desktop/) | The Windows app |
| [`apps/android/`](apps/android/) | The Android app |
| [`installer/windows/`](installer/windows/) | Builds the setup file |
| [`website/`](website/) | The download page |
| [`docs/`](docs/) | Documentation. Start with [one app on each device](docs/one-app.md) |
| [`services/relay/`](services/relay/), [`deploy/relay/`](deploy/relay/) | Support server of version 1. Version 2 does not use it |
| [`deploy/skycua/`](deploy/skycua/) | Sets up [SkyCUA](docs/skycua.md) for the AI helper on a rented computer |

Changes are welcome, see [CONTRIBUTING.md](CONTRIBUTING.md). NodeDesk is licensed under [GPL-3.0](LICENSE), with [one additional permission](LICENSE-EXCEPTION.md) for the sign-in libraries of Google in the phone app. The licences of the software inside it are in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

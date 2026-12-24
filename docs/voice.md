# Control Windows by voice

Voice control is part of NodeDesk for Windows and works on the PC it runs on. The speech model for US English is included. It needs no internet connection, account or other program.

## First minute

1. In Windows Sound settings, choose your headset as the default input and output. Check that desktop apps can use the microphone.
2. Open NodeDesk, go to **Settings → More tools → Voice control** and press **Ctrl+Alt+F9** or select **Start voice control**. A small **Stop mic** panel stays visible over other apps.
3. Wait for the greeting to finish. Say **“Computer list windows.”** After the list finishes, say **“Computer switch one.”** Check the result by asking **“Computer where am I?”**
4. Say **“Stop listening”** to end the session. You can also use **Ctrl+Alt+F9** while the microphone is active, even during a spoken reply, or select **Stop mic**.

Speak one command at a time, with a short silence after each. NodeDesk ignores microphone input while it speaks to avoid hearing its own answers. This is a set of English commands. It cannot see the screen or interpret arbitrary requests. The [AI helper](../README.md#let-the-ai-helper-do-it) can, but you use it from your phone or another PC, and it needs the internet and a key of your own.

## What to say

| Goal | Spoken commands |
| --- | --- |
| Hear examples | “Computer help” |
| Open an app | “Computer open files”, “Computer open notepad”, “Computer open calculator”, “Computer open settings” or “Computer open browser” |
| Find a window | “Computer list windows”, “Computer more windows”, “Computer switch two”, “Computer where am I” |
| Navigate a supported app | “Computer list controls”, “Computer more controls”, “Computer choose one”, then “Computer confirm” or “Computer cancel” |
| Read highlighted text | “Computer read selection” |
| Check status | “Computer time” or “Computer battery” |
| Adjust playback | “Computer volume up”, “Computer volume down”, “Computer play pause” |
| Take a note | “Computer take a note”, then one sentence. After the read-back, say “Computer save note” or “Computer cancel” |
| Pause actions | “Computer pause” keeps the microphone on. Say “Computer resume” to continue |
| Release the microphone | “Stop listening” or “Computer stop listening” |

Lists have up to five choices per page. Say the number from **one** to **five** for the current page. Only supported navigation buttons and links with recognized English labels are offered. Listen to the label before confirming within ten seconds. If you wait too long or the window changes, list the controls again. Windows can prevent switching focus. Reading depends on the app exposing its text selection to Windows UI Automation and is limited to 240 characters.

The browser command opens Google in the default browser. An app or site that you open may use the internet. Voice control itself processes speech on the Windows PC running NodeDesk. It does not use your clipboard or send audio to a transcription service.

## Use a headset over Remote Desktop

On the PC in front of you, open **Settings → More tools → Windows Remote Desktop** in NodeDesk and choose **Use my microphone there**. Sign in as usual. Make sure the remote session can record from your client and play audio back to your headphones. Open NodeDesk **inside the remote session**, then start voice control there. The same Windows installer is needed on the remote PC for voice actions. For ordinary RDP microphone and clipboard use, only the local installation is needed.

Keep local voice control off when using it remotely. Starting voice on your local desktop controls that desktop. A phone or PC that is connected through NodeDesk sends no microphone sound yet. Windows Remote Desktop carries the microphone between two PCs, unless a company policy forbids it.

## Privacy and troubleshooting

- Anyone within earshot of an active microphone, including recorded speech, can issue commands. Recognition can make mistakes. Use headphones in a private room. Stop voice control before handling sensitive content.
- Windows reads titles, supported controls and requested selected text aloud. The app filters known sensitive windows and password fields, but cannot reliably identify every secret. A website controls its own button labels. Only confirm actions in trusted apps.
- Notes stay in memory until you save them as new plain-text files in **Documents → NodeDesk Notes**. Your Documents folder may be synced or backed up. Cancelling a note, pausing, or stopping drops the unsaved draft. A note is limited to one utterance and 400 characters.
- The microphone normally closes on stop, leaving the voice control page, Windows session lock or disconnect, app exit, or after four hours. Pause still listens for resume and stop. Closing voice control leaves any RDP microphone redirection or other audio-sharing session under its own controls.
- If startup fails, check Windows microphone access and playback, close apps using the device exclusively, and check for another app using the same shortcut. Use the official x64 installer with its bundled model. If the audio devices change, stop and start voice control again.

See [the test record](testing.md) for automated coverage and hardware checks still needed.

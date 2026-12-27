# Plan: a better phone app

The owner asked for this plan on 27 December 2026. Most people will use NodeDesk from a phone, so the phone app comes first. The first two of [six steps](#steps) are built: touch in 2.0.0-preview.9, the microphone in 2.0.0-preview.10. The rest is not.

For the review, every page, text and gesture of 2.0.0-preview.8 was read as if by somebody who opens the app for the first time. The numbers come from the program itself and from the log of the owner's laptop.

## What the owner noticed

| What happened | Why | What changes |
| --- | --- | --- |
| The PC did not hear a voice from the phone | NodeDesk did not send the microphone. It does since 2.0.0-preview.10, if the PC has a virtual microphone | [The microphone](#the-microphone-and-skydive) |
| The pointer is sometimes too large | In **Touchpad** every pointer is drawn 32 dp high. On an upright phone that is about six times as tall as in the picture. Flat pointers are stretched to the same height, so the arrow at the edge of a window gets about 80 dp wide | Done: 24 dp at the longer side, and zooming in does not enlarge it. Later everybody can choose the size |
| The context menu is hard to open | In **Touch** only holding opens it, in **Touchpad** only a tap with two fingers. A finger that slips by 8 dp while it holds scrolls instead | Done: both ways work in both modes, and a finger may slip. Later time and slip can be chosen |
| Too little can be adjusted | There is no page for settings. The toolbar has the mode, the quality and the sound | [Settings](#settings) |

## Gestures

This is how it starts. What says *later* is not built yet. In the end, everything can be changed.

| Gesture | Touch | Touchpad |
| --- | --- | --- |
| One, two or three taps | Click, double-click, triple-click | The same |
| Hold, then lift | Right-click | Right-click |
| Hold, then move | Drag | Moves the pointer |
| Tap, then drag at once | Drag | Drag |
| Drag | Scroll | Moves the pointer |
| Tap with two fingers | Right-click | Right-click |
| Drag with two fingers | Moves the picture. Scrolls if it is not zoomed in (*later*) | Scroll |
| Spread or pinch | Zoom | Zoom |
| Tap with three fingers | Middle click (*later*) | The same (*later*) |
| Swipe with three fingers | Sideways: the last window. Up: all windows (*later*) | The same (*later*) |
| Volume buttons | Volume | Volume |

Later each gesture can get another action, separately for the two modes: any click, scroll, drag, zoom, keyboard, toolbar, microphone, copy, paste, undo, Esc, Enter, back, the last window, all windows, the desktop, the Start menu, keys of one's own, or nothing.

- **A tap stays quick.** It clicks at once and does not wait for a second one. Whoever gives two taps another action than a double-click makes every single tap about a third of a second slower. The page says so.
- **The menu opens when the finger is lifted**, after a short buzz, as on a touch screen of Windows. So holding and moving can drag.
- **Resting is not holding.** On the touchpad a finger that lies still for longer than 1.5 seconds does nothing.
- **A swipe down with three fingers has no action at first**, because some phones take a screenshot then. The edges of the phone belong to Android, so no gesture starts there.
- **Without gestures** it works too: the button **Right-click** in the toolbar counts for the next tap. The round button shows it until then, and Back turns it off.
- **Later, a field for trying** says what NodeDesk recognized. It works without a PC. On an upright phone, two mouse buttons can use the empty space below the picture.

## Settings

One page, opened from the list of PCs and from the toolbar. What most people need is at the top, the rest is behind **More**. Every change counts at once and stays on this phone. One button brings back how it was at the start.

| Group | What can be chosen |
| --- | --- |
| Pointer | Size, speed, whether fast movements go further |
| Touch | Mode, the action of each gesture, how long to hold (0.25 to 1 second, at first as everywhere on the phone), how far a finger may slip, vibration |
| Scrolling | Speed and direction |
| Picture | Quality, whole or filling the phone at the start, turning with the phone or not |
| Keyboard | Opens by itself or not, which extra keys, keys of one's own |
| Sound and microphone | Sound at the start, microphone as a switch or only while a button is held |
| Toolbar | Which buttons in which order, size of the round button |
| Connection | How long it stays in the background (today 10 minutes), saving data on mobile networks |
| Safety | Fingerprint or PIN of the phone before a connection |
| About | Version, updates, saving a report |

## The microphone and Skydive

The owner's idea is right: Skydive runs on the laptop, and the phone needs nothing of it. It has been [part of the ChatGPT app for Windows](https://openai.com/index/meet-skydive/) since 18 December 2026 and is already on the owner's laptop. NodeDesk only has to make the voice from the phone the microphone of the PC.

1. The person taps **Microphone**. Android asks for the permission the first time.
2. The voice goes to the PC over the same encrypted connection. As plain speech it needs about a quarter of a megabit per second, which takes no new library and adds no delay. Older versions ignore it.
3. Programs only hear it if Windows has a virtual microphone. The owner's laptop already has one, so nothing is installed there. NodeDesk plays the voice into it, and makes it the microphone of Windows for that time.
4. The phone removes the echo of what the PC plays.

**Other PCs** have no virtual microphone. NodeDesk would need a driver of its own, and Windows loads new drivers of this kind [only with a signature from Microsoft](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/kernel-mode-code-signing-policy--windows-vista-and-later-). That is more work than the driver for [a closed lid](virtual-screen.md), so it comes last. Until then a button **Speak** turns speech into text on the phone and types it on the PC. That needs no driver.

**Safe without anybody doing anything.** The microphone is off whenever a connection begins. While it is on, the phone and the PC both show it. It goes off with the connection, with the phone's screen and when another app is opened. Nothing is recorded. The PC gets its own microphone back, also after a crash.

**Since 2.0.0-preview.10 this is built in**, for PCs with a virtual microphone. **Speak** for other PCs is not. Skydive needs [a plan that includes it](https://help.openai.com/articles/20001745). A free offer of up to 60 minutes a week ends on 2 January 2027.

**The trial before that** (27 December 2026, on the owner's laptop):

- A program may change the microphone of Windows without a question. A second program put it back on time by itself.
- A voice played into the virtual sound cable arrives at its other end.
- Another program on the laptop already sends the sound of the room into that cable. The voice of the phone would be mixed with it, so NodeDesk makes it silent meanwhile.
- **Skydive hears it.** It listened to the cable once that was the microphone of Windows. A computer voice asked it to open the Calculator and then to close it. Both worked at the first try, within about 5 seconds of the spoken words. The microphone was switched before Skydive began to listen; a switch while it listens is not tried.
- Skydive's window is protected by Windows, so the trial's tools could not press its microphone button and the owner did. Whether NodeDesk can press it from the phone is not known.
- Skydive goes on listening until somebody turns it off. If the PC's own microphone comes back before that, it may hear the room.
- Later that evening a computer voice came through NodeDesk's connection into the cable, and the laptop's microphone came back afterwards, also after a crash.
- Still open: a real person's voice from a phone, and whether Skydive works while somebody controls the PC. It can pause when somebody uses the mouse or the keyboard.

## The first minutes

| Today | Better |
| --- | --- |
| Before signing in, nothing says that the PC needs NodeDesk too. Afterwards the page says to install it, but not where | Both steps are on the first page, with the address for the PC and a button to send it to oneself |
| The gestures are explained as a list, once for each mode (2.0.0-preview.9) | At the first connection people try four things on the real picture: click, menu, scroll, zoom. They can skip it. **Touchpad** has its own |
| On an upright phone the PC fills a bit more than a quarter of the screen, and its text is hard to read | A hint to turn the phone, once, and a button that fills the screen |
| The keyboard takes two taps every time | It opens by itself when somebody taps a text field on the PC |
| The PC updates itself. The phone does not, and does not mention new versions. If the two no longer fit, the text does not say which one is old | The phone looks for new versions too and offers them. Android asks before it installs one, and refuses a file with another signature |
| Photos can only be sent from inside a connection | NodeDesk is in Android's **Share** menu |
| Whoever holds the unlocked phone can use the PC | Fingerprint or PIN, for those who turn it on |
| If something fails, nobody can see why | **Save a report**, without names, addresses or anything typed |
| All texts are in English | They are all in one file already, so other languages can follow |

## Steady

- **The picture stands still while NodeDesk opens the screen again.** That happens at the start of a connection, when the size changes and when somebody comes back to the app. On the evening of 27 December it happened 11 times in 20 minutes and mostly took between 0.6 and 2.8 seconds, once 6. With a 4K monitor it had taken about 0.4 seconds. The old picture has to go on until the new one is there, and the slow opening has a cause that has to be found.
- **Short interruptions.** On the same evening the phone was gone three times and back after 2 to 4 seconds. The log did not say why. Since 2.0.0-preview.9 it does: the other device ended it, nothing was heard any more, or somebody ended it at the PC. So the next evening shows whether there is something to repair.
- **Few phones were tried:** the owner's and a simulated one with Android 16. Every step below is tried on simulated phones with an old, a middle and the newest Android, upright, lying, with large letters and over a bad network.

## Steps

| Step | What | Good when |
| --- | --- | --- |
| 1. Touch repairs. **Done**, in 2.0.0-preview.9 | Pointer, both ways to the menu, hold and drag, the button **Right-click**, help for **Touchpad**, the toolbar that closes too early, the reason in the log | On a simulated phone the menu opened 20 times out of 20, both ways in both modes, see [the results](testing.md#results). The owner's fingers decide |
| 2. Microphone. **Built**, in 2.0.0-preview.10, without **Speak** | A short trial with Skydive on the owner's laptop, then built in, with **Speak** for other PCs | Skydive carries out ten spoken orders from the phone, and the laptop has its own microphone back afterwards |
| 3. Settings and own gestures | The page, all actions, what says *later* above, the field for trying | Everything is the same after a restart, and one button brings back the start |
| 4. The first minutes | The table above, with updates | Somebody new gets from the download to the first click without a question |
| 5. A steady picture | The two repairs above | On a good network the picture never stands still for more than half a second |
| 6. Later | A microphone for every PC, languages, a store | Decided one by one |

Steps 1 to 5 are published as previews, one after the other.

**These need a yes of their own:** changing the microphone of the laptop for the trial in step 2, downloading older versions of Android for the simulated phones, and in step 6 every account, signature and cost.

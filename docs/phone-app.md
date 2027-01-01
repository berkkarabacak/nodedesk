# Plan: a better phone app

The owner asked for this plan on 27 December 2026. Most people will use NodeDesk from a phone, so the phone app comes first. The first three of [six steps](#steps) are built: touch in 2.0.0-preview.9, the microphone in 2.0.0-preview.10, and settings with own gestures in 2.0.0-preview.11. The rest is not.

For the review, every page, text and gesture of 2.0.0-preview.8 was read as if by somebody who opens the app for the first time. The numbers come from the program itself and from the log of the owner's laptop.

## What the owner noticed

| What happened | Why | What changes |
| --- | --- | --- |
| The PC did not hear a voice from the phone | NodeDesk did not send the microphone. It does since 2.0.0-preview.10, if the PC has a virtual microphone | [The microphone](#the-microphone-and-skydive) |
| The microphone has to be turned on every time. Its button is hard to reach, and closing its sign at the top turns it off | It was off whenever a connection began, and its only button was in the toolbar | Done: it is on by itself, [like the one of a laptop](#the-microphone-and-skydive). Its sign is a small green dot, and closing what it says changes nothing. The button is below the picture or beside the round button |
| A phone should be like a touchpad. From PC to PC the pointer should be where one points | The phone began with **Touch** | Done: it begins with **Touchpad**, see [Gestures](#gestures). The PC app sends the pointer straight to the place, as before |
| The pointer is sometimes too large | In **Touchpad** every pointer is drawn 32 dp high. On an upright phone that is about six times as tall as in the picture. Flat pointers are stretched to the same height, so the arrow at the edge of a window gets about 80 dp wide | Done: 24 dp at the longer side, and zooming in does not enlarge it. The settings have 16, 24 and 36 dp |
| The context menu is hard to open | In **Touch** only holding opens it, in **Touchpad** only a tap with two fingers. A finger that slips by 8 dp while it holds scrolls instead | Done: both ways work in both modes, and a finger may slip. How long to hold and how far to slip are in the settings |
| Too little can be adjusted | There was no page for settings. The toolbar had the mode, the quality and the sound | Done: [Settings](#settings) |
| Zooming goes to the pointer and not to the fingers | In **Touchpad** the pointer was the centre of the zoom | Done: in both modes the place between the two fingers stays between them. If the pointer is out of sight afterwards, it comes to the nearest place that can be seen, and the picture stays |
| The keyboard is hard to close | It took the toolbar, or the small arrow of Android | Done: a key at the right end of the key row, pulling the row down, holding the round button, or one touch on **Keyboard**, which also opens it |

## Gestures

This is how it starts. All of it is built. A phone begins as a touchpad since 28 December 2026. Who chose **Touch** before keeps it. Who never chose gets the touchpad and its help once. What the last column marks can get another action in the settings, separately for the two modes.

| Gesture | Touchpad | Touch | Can be changed |
| --- | --- | --- | --- |
| One, two or three taps | Click, double-click, triple-click | The same | |
| Hold, then lift | Right-click | Right-click | Yes |
| Hold, then move | Moves the pointer | Drag | |
| Tap, then drag at once | Drag | Scroll | |
| Drag | Moves the pointer | Scroll | |
| Tap with two fingers | Right-click | Right-click | Yes |
| Drag with two fingers | Scroll | Scroll. Moves the picture when it is zoomed in | To the left and to the right |
| Spread or pinch | Zoom, around the fingers | The same | |
| Tap with three fingers | Middle click | The same | Yes |
| Swipe with three fingers | Left: the next desktop. Right: the previous one. Up: all windows. Down: nothing | The same | Yes, each direction |
| Volume buttons | Volume | Volume | |

The actions are: right-click, middle click, double-click, the phone's keyboard, the toolbar, the last window, all windows, the next and the previous desktop, showing the desktop, the Start menu, the task manager, copy, paste, undo, Esc, Enter, back in the browser, filling the screen, the microphone, a shortcut of one's own, or nothing. A tap and a drag with one finger always stay what they are.

- **A tap stays quick.** In **Touch** the button goes down and up in the moment in which the finger is lifted. So a tap followed by a drag does not drag there: holding does. In **Touchpad** the button comes up about a quarter of a second later, because a drag may follow. Two taps cannot get an action of their own, because every single tap would have to wait then.
- **The menu opens when the finger is lifted**, after a short buzz, as on a touch screen of Windows. So holding and moving can drag, whatever holding alone does.
- **My shortcuts** (new in 2.0.0-preview.11) are up to 20 combinations of keys with a name, such as Ctrl + Alt + K. They are good for one's own scripts: a script on the PC waits for the keys, and a gesture or a button on the phone presses them. F13 to F24 never get in the way of anything else, because no keyboard has them. A new one can be made on the page of a gesture and is chosen there at once. With a PC on the screen, **Try it** presses the keys.
- **Two fingers to the side** scroll at first. With another action they do it once per movement, and up and down go on scrolling. In **Touch** a zoomed picture is still moved.
- **Resting is not holding.** On the touchpad a finger that lies still for longer than 1.5 seconds does nothing.
- **A swipe down with three fingers has no action at first**, because some phones take a screenshot then. The edges of the phone belong to Android, so no gesture starts there.
- **Without gestures** it works too: the button **Right-click** in the toolbar counts for the next tap. The round button shows it until then, and Back turns it off.
- **A field for trying** in the settings says what NodeDesk recognized. It works without a PC, with the same code as the picture.
- **Below the picture**, an upright phone has a bar with the most used buttons and the toolbar. Where there is no room for it, a round button stands on the picture instead, with up to four shortcuts beside it: the keyboard, speaking and the microphone at first. The bar has the same shortcuts, so they are one tap away however the phone is held.

## Half open, like a small laptop

Since 2.17.0. A foldable phone that stands on the table half open, with the fold lying across, shows the picture of the PC above the fold. Below it are the keys and a touchpad.

- **The keys** are those of the see-through keyboard, but solid. They are there by themselves until the person hides them, and then the touchpad gets their room. They write languages with Latin letters. Whoever has another language on the phone gets the phone's own keyboard instead, when it is asked for.
- **Fingers below the fold** always move the pointer. Above it they do what the mode says, so in **Touch** a tap on the picture counts there.
- **Cards and the menu** stay above the fold. The AI helper takes the place of the keys.
- **It needs room:** at least 200 dp above the fold and 240 dp below it. With the fold upright, like a book, nothing changes.

The code is in [`Lap.kt`](../apps/android/app/src/main/kotlin/dev/nodedesk/app/Lap.kt).

## The PC's screen fits the phone

Since 2.18.0. **Fit to this phone** in the menu, also under **Picture** in the settings. It is off at first. While it is on, every PC that knows how gets the shape of this phone when it connects, and again one second after the phone was turned or folded. Size and size of text can be chosen by hand in the same place. That choice is for one connection: it stays when the phone is turned, and it goes when the phone is folded. If another device has the screen already, or the PC cannot do it, one sentence says so. The PC's side is in [the contract](one-app.md).

## Settings

A short menu that fits on one screen, opened from the list of PCs, from the page for signing in and from the toolbar. Each entry opens a page of its own (since 2.14.0). Every change counts at once. Since 2.16.0 most of them also count on the person's other phones, see [shared settings](one-app.md#shared-settings). **Put everything back** brings back how it was at the start, but a microphone that was turned off stays off. What says *later* is not built yet.

| Page | What can be chosen |
| --- | --- |
| Account | Who is signed in, the other phones of the account, whether all devices have the same settings (since 2.16.0), signing out |
| Shortcuts | Since 2.19.0. Gestures and buttons for changing between PCs, also for one certain PC. The action of each gesture, the list of one's own shortcuts |
| Touch and pointer | Mode, the field for trying. Speed and size of the pointer, whether fast movements go further. Speed and direction of scrolling. How long to hold (0.25 to 1.5 seconds, at first as everywhere on the phone), how far a finger may slip |
| Keyboard and clipboard | Sharing the clipboard. The phone's own one or a see-through one on the picture (since 2.1.0), with its letters and how much one sees through it. Opens by itself or not, which extra keys. *Later:* one's own shortcuts there too |
| Sound and microphone | Sound. Whether the loudspeakers of the PC are off meanwhile. The microphone is on by itself, only when the person turns it on, or only while a button is held |
| Toolbar and buttons | Up to four shortcuts, also one's own, which buttons the bar has, the order of both, size of the round button |
| Picture | Quality, less data on mobile networks (since 2.15.0), whole or filling the phone at the start, turning with the phone, always upright or always sideways (not on tablets, which do not turn for an app) |
| This phone | Whether the phone asks for its own lock before a connection, whether the screen stays on, vibration, dark or light pages or like the phone (since 2.15.0), colours of the phone's wallpaper, putting everything back. A connection stays for 10 minutes in the background. Longer would be an empty promise, because Android stops apps there |
| New versions | Whether NodeDesk looks for them, looking now, loading and installing one |
| About NodeDesk | Version, licences, privacy, sending a report (since 2.15.0) |

## The microphone and Skydive

The owner's idea is right: Skydive runs on the laptop, and the phone needs nothing of it. It has been [part of the ChatGPT app for Windows](https://openai.com/index/meet-skydive/) since 18 December 2026 and is already on the owner's laptop. NodeDesk only has to make the voice from the phone the microphone of the PC.

1. The microphone is on by itself, like the one of a laptop. The first time, the phone says what for and Android asks for the permission. If the permission ends, for example after **Only this time**, both ask again. **Microphone** in the bar or beside the round button turns it off and on.
2. The voice goes to the PC over the same encrypted connection. As plain speech it needs about a quarter of a megabit per second, which takes no new library and adds no delay. That is about 115 MB in an hour, also while nobody speaks. So on mobile data and other networks that cost by the amount, silence is not sent. Older versions ignore it.
3. Programs only hear it if Windows has a virtual microphone. The owner's laptop already has one, so nothing is installed there. NodeDesk plays the voice into it, and makes it the microphone of Windows for that time.
4. The phone removes the echo of what the PC plays.

**Since 2.12.0** NodeDesk brings a ready-made one along and sets it up with one button, see [the contract](one-app.md). What follows was the state before. **Other PCs** have no virtual microphone. NodeDesk would need a driver of its own, and Windows loads new drivers of this kind [only with a signature from Microsoft](https://learn.microsoft.com/en-us/windows-hardware/drivers/install/kernel-mode-code-signing-policy--windows-vista-and-later-). That is more work than the driver for [a closed lid](virtual-screen.md), so it comes last. Until then **Speak to type** turns speech into text on the phone and types it on the PC. That needs no driver.

**Safe without anybody doing anything.** The microphone is never on without the permission of Android, and only while the person sees the page of the PC. Whoever turns it off has it off in later connections too. While it is on, the phone and the PC both show it: the phone with a green dot, and a tap on it leads to **Turn off**. It goes off with the connection, with the phone's screen and when another app is opened, and comes back with the page. Nothing is recorded. The PC gets its own microphone back, also after a crash.

**Since 2.0.0-preview.10 this is built in**, for PCs with a virtual microphone. Since 2.0.0-preview.11 it is on by itself, once the person has allowed it. **Speak to type** for all PCs is built in since 2.4.0. Skydive needs [a plan that includes it](https://help.openai.com/articles/20001745). A free offer of up to 60 minutes a week ends on 2 January 2027.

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
| Before signing in, nothing said that the PC needs NodeDesk too. Afterwards the page said to install it, but not where | Built: the first page says so, and there and in the empty list a button sends the address for the PC to oneself |
| The gestures are explained as a list, once for each mode (2.0.0-preview.9) | At the first connection people try four things on the real picture: click, menu, scroll, zoom. They can skip it. **Touch** has its own |
| On an upright phone the PC fills a bit more than a quarter of the screen, and its text is hard to read | Built: **Fill the screen**, in the toolbar and as a choice for the start. Not built: a hint to turn the phone, once |
| The keyboard takes two taps every time | Built: it opens by itself when somebody taps a text field on the PC, and one touch opens or closes it |
| The PC updated itself. The phone did not, and did not mention new versions. If the two no longer fitted, the text did not say which one was old | Built, in 2.0.0-preview.13: the phone offers new versions below the list of PCs and in the settings, see [ADR 0005](adr/0005-phone-updates.md). If a connection ends because of an old version, the page says which of the two it is |
| Photos can only be sent from inside a connection | Since 2.0.0-preview.12: **Send files** beside every PC in the list. They go to its Downloads folder without opening the PC, and wait if it is not there. What is not there yet ends with the app. Since 2.5.0 NodeDesk is in Android's **Share** menu, files go on when the app is left, and a PC sends files and folders to the phone. Not built: folders from the phone |
| Whoever holds the unlocked phone can use the PC | Since 2.0.0-preview.17: **Unlock before connecting** in the settings, off at first. What it does not stop stands in the [guide about security](security.md#known-limits) |
| If something fails, nobody can see why | Built, in 2.15.0: **Send a report** on the phone and **Save a report** on the PC, without names, addresses or anything typed |
| All texts are in English | They are all in one file already, so other languages can follow |

## Steady

- **The picture stands still while NodeDesk opens the screen again.** That happens at the start of a connection, when the size changes and when somebody comes back to the app. On the evening of 27 December it happened 11 times in 20 minutes and mostly took between 0.6 and 2.8 seconds, once 6. With a 4K monitor it had taken about 0.4 seconds. Since 2.0.0-preview.11 the PC opens its screen much less often: once at the start, with the right quality at once, not again when the size of the picture stays the same, and not at all when somebody is away from the app for less than a minute. A slow link has to prove that it is slow before it gets a smaller picture. Another display, another quality and a turned phone can still need an opening, and why it is so slow is not found yet. The log now says how long each part of it takes, so the next evening shows it. Checked with a pretended PC only.
- **Clicks seem slow to the owner.** The log now also says how long a click takes to Windows, until a new picture leaves and until the phone shows it. So far nobody has looked at these numbers with real devices. The most likely reason for two seconds: the phone's decoder keeps the newest picture until another one comes, and the phone gave up on it after exactly two seconds. Since 2.0.0-preview.11 the phone answers such a picture early, so the next one comes and pushes it out. The PC now also sends three tiny pictures after the last change, which push it out sooner. Tried with the code of both sides, a pretended decoder and a pretended network: with one kept picture a click at home takes about 55 ms instead of 2200, and with the published phone app too. With the new phone app and a published PC it takes about 127 ms. On a mobile network most clicks take about 180 ms as before, but the slowest of 24 took 412 instead of 2737. With two kept pictures a click takes about 85 ms at home, with four about 200, and 440 on a mobile network. With that many, the published app is faster after its first one or two slow clicks (30 ms at home, 190 on a mobile network), because it changes to Android's own decoder, which keeps nothing. The line about clicks in the PC's log also counts requests for a key picture and clicks that came too late. Whether the owner's phone keeps pictures at all, its log will say.
- **Short interruptions.** On the same evening the phone was gone three times and back after 2 to 4 seconds. The log did not say why. Since 2.0.0-preview.9 it does: the other device ended it, nothing was heard any more, or somebody ended it at the PC. So the next evening shows whether there is something to repair.
- **Few phones were tried:** the owner's and a simulated one with Android 16. Every step below is tried on simulated phones with an old, a middle and the newest Android, upright, lying, with large letters and over a bad network.

## Steps

| Step | What | Good when |
| --- | --- | --- |
| 1. Touch repairs. **Done**, in 2.0.0-preview.9 | Pointer, both ways to the menu, hold and drag, the button **Right-click**, help for **Touchpad**, the toolbar that closes too early, the reason in the log | On a simulated phone the menu opened 20 times out of 20, both ways in both modes, see [the results](testing.md#results). The owner's fingers decide |
| 2. Microphone. **Built**, in 2.0.0-preview.10, without **Speak** | A short trial with Skydive on the owner's laptop, then built in, with **Speak** for other PCs | Skydive carries out ten spoken orders from the phone, and the laptop has its own microphone back afterwards |
| 3. Settings and own gestures. **Built**, in 2.0.0-preview.11 | The page, all actions, the gestures with three fingers, the field for trying, the bar, the keyboard that opens by itself | Everything is the same after a restart, and one button brings back the start. Tests check both. The owner's fingers decide about the rest |
| 4. The first minutes | The table above, with updates | Somebody new gets from the download to the first click without a question |
| 5. A steady picture | The two repairs above | On a good network the picture never stands still for more than half a second |
| 6. Later | A microphone for every PC, languages, a store | Decided one by one |

Steps 1 to 5 are published as previews, one after the other.

**These need a yes of their own:** changing the microphone of the laptop for the trial in step 2, downloading older versions of Android for the simulated phones, and in step 6 every account, signature and cost.

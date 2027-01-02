# Testing

## What is tested automatically

| Part | What the tests prove |
| --- | --- |
| [`crates/wire`](../crates/wire/) | Messages keep their written form, unknown messages of newer versions are ignored, video headers are repaired, the speed control keeps the delay small on slow, fast and distant links, also while a file is on its way, names of files from another device are cleaned, nonsense from the other side does no harm, and an example of every message of every version is still understood |
| [`crates/account`](../crates/account/tests/whole.rs) | Signing in to a pretended Google with a pretended browser, the list of devices, renaming and removing, a device that was installed again, what happens when Google is silent, busy, full or ends the sign-in |
| [`crates/link`](../crates/link/) | Two devices connect by their ids, a refused device learns why, asking whether a PC is there, and on a slow line a click does not wait for the voice |
| [`crates/files`](../crates/files/) | Files and folders between two devices without a screen, on real disks and real connections. The disk: 100,000 made-up names, links, a full disk, unfinished files, a file that changes while it is read, and that nothing lands outside of Downloads. The way there: a connection that breaks ten times in one file, a restart and a crash on either side, cancelling on both sides, a lost last word, 10,000 small files, devices that lie, and that nothing arrives twice. Reading again at the end finds a byte that changed on the disk, leaves alone what somebody moved, and goes on after a break. A paused batch waits and goes on, also after weeks, and a very large one takes no detour by itself |
| [`crates/viewer`](../crates/viewer/) | What the list says about the PCs. If a line is too slow for the voice, words are lost and do not come later and later |
| [`crates/host`](../crates/host/tests/whole.rs) | Whole connections between real viewers and a real host with a pretended PC, all signed in to a pretended Google: who gets in and who does not, removing, signing out, turning access off, several devices on one PC at the same time, [files that are pasted](../crates/host/tests/whole/pasted.rs) in both directions, a black screen until somebody at the PC presses a key, calling a PC that sleeps, coming back after a break, locked screen, slow links, a phone whose decoder keeps the newest picture, the voice from the phone, also after a long silence, speech that the PC turns into text, a PC that gets a virtual microphone, text and [pictures on the clipboard](../crates/host/tests/whole/copied.rs) in both directions and turned off, released keys, one device that is connected to two PCs, and files in both directions with cancelling, a lost connection, a full disk, false names and sizes, and older versions. [Files from PC to PC](../crates/host/tests/whole/files.rs) go through their own connection while a phone watches the screen, wait for an older PC until it is updated, go on after connections were off, keep both PCs awake, and leave nothing in the log that says what they were. [The guard of that connection](../crates/host/tests/whole/door.rs) lets nobody in who may not see the screen. [Another test](../crates/host/tests/clicks.rs) measures how long it takes from a click until the phone shows the result, with the phone's own code for pictures and decoders that keep up to four of them |
| [`crates/helper`](../crates/helper/tests/work.rs) | Whole tasks with a pretended AI service: steps, questions, pausing, stopping, a PC that nobody watches, a service that refuses, is busy or does not know the key, and that nothing gets to Windows after **Stop** |
| [`crates/admin`](../crates/admin/) | Events stay the same on the way to the part with more rights, it ends with NodeDesk and refuses nonsense, and nobody else can be given these rights. The test of the setup file on GitHub turns it on, lets it move the pointer and removes it |
| [`crates/speech`](../crates/speech/) | How sound comes in and lines of text go out. The setup file is only built if the program starts with both of its models |
| [`crates/screen`](../crates/screen/), [`crates/controls`](../crates/controls/) | Picture sizes, encoding, that a picture without news changes nothing for the viewer (with the encoders of the PC and made-up pictures), that eight viewers get pictures at the same time, pointer positions, keys, clipboard rules. Tests that need a real screen or sound device are ignored by default. GitHub runs those that click and type in windows of their own |
| [`apps/desktop`](../apps/desktop/) | The window's pages with a pretended engine, tabs with several PCs, the commands, the settings, and that the microphone of a device is announced once in a visit. A look at every page in windows of many sizes: text that is cut off, too small or hard to read, buttons without a name, and lists without room. Then the look goes through each page with the keyboard alone: everything can be reached, the line around it can be seen whole, and what a screen reader reads has names, headings and no doubles |
| [`apps/android`](../apps/android/) | Touch, zoom and keyboard translation, the texts for every event. Thousands of made-up movements of fingers: no button stays down, a resting finger is one right-click, a slow phone sends the same clicks as a fast one. The microphone is never on without the permission, while nobody sees it or against the last choice, tried with every combination of its rules. On networks that cost by the amount, silence is not sent and no first word is cut. The buttons beside the round button leave the line that is typed into and the microphone's sign free, in 20,000 made-up windows. Messages of every version are understood, and damaged ones do not stop the app. The Kotlin and the Rust half know the same functions. A script uses the whole app on a simulated phone |
| [`apps/web`](../apps/web/) | The browser page with a pretended PC: signing in and out, the temporary entry, the short way in the right order, and the same rules for browsers at every server. `crates/host` tests that a browser which claims everything gets no files and no microphone, and has to go when its time is over or its entry is gone |
| [`installer/names.mjs`](../installer/names.mjs) | Nothing that people read names another product |

[CI](../.github/workflows/ci.yml) runs them for every change. Two of its jobs are new and may fail for now without stopping a change:

- **Real mouse and keyboard on Windows** clicks and types in small windows of the test on one of GitHub's PCs.
- **Android app on a simulated phone** runs the 41 steps of [`try.sh`](../apps/android/try.sh) with a pretended PC. It looks for the saved PCs, opens one, taps in a text field, writes, turns the phone, taps and drags the shortcuts beside the round button, opens the settings, makes the shortcut Ctrl + Alt + F13 and uses it, leaves the app and comes back, breaks the connection, and goes back to the list. It also sends a file to a PC that is not open, and turns the phone meanwhile. Another app shares a file, and a PC sends one to the phone. A picture that is copied on the PC gets onto the phone's clipboard, from there back to the PC, and not at all while sharing is turned off. The list offers a newer version, nothing is loaded without a yes, and loading stops while a PC is open. The microphone has to be on only after the help, off in the background, and on again afterwards. It also taps twice quickly, taps on the picture while a finger rests on a button, moves a real mouse and turns its wheel, and looks whether a screen reader finds what is behind a card. A test keyboard in the debug app presses Shift in the middle of a word and marks text with Shift and an arrow. The letter must be large, and Shift must never stay down on the PC. It is not the keyboard of a real phone, so writing with that one is still for a person. The permission is given before. At the end it is taken away: NodeDesk's own question has to come, and after **Not now** never again. With **Unlock before connecting**, a wrong PIN must not open a PC, and the right one has to. Android's question is not part of this. It fails if something is missing or if the app crashed.

These need a person, and the list below has them:

- how a real phone on a real mobile network feels, with real fingers
- whether the phone's keyboard opens by itself. Most simulated phones say that they have a real one, and then it stays closed
- sound, the microphone and a real voice: soft speech after a silence on mobile data, and speaking into the phone's own keyboard while the microphone is on
- Android's question before the microphone goes on the first time, and a real screen reader
- whether the buttons beside the round button are easy to reach and in nobody's way
- a closed lid, a locked PC, a screen saver and a restart
- signing in at the real Google
- the Task Manager and other programs that run as administrator
- updating over an older version, on the phone also through NodeDesk itself. [`try-update.sh`](../apps/android/try-update.sh) does that on a simulated phone with Android 16, before a release. Other versions of Android and the phones of other makers ask in their own way
- files between two real devices without a screen, step 15 below, and what a real laptop on battery does meanwhile

A few tests stay ignored everywhere, because they keep the PC awake, end its screen saver, change its power plan, play a tone or use the internet. `cargo test -- --ignored` in their folder runs them on your own PC.

## Try it with real devices

Use your own PC and phone. Use an empty document and harmless text.

1. **First connection.** Install both apps and sign in on both with the same account. Write down every question that Windows, Android or Google asks. The PC is in the phone's list within 15 seconds. Tap it, and its screen appears within a few seconds.
2. **Work.** Open a program, type a sentence with capitals and accents, right-click by holding and with two fingers, scroll a long page, move a window, zoom in and out, change to touch and back. Open and close the keyboard with its button, with the phone upright and lying. Drag the round button to the other side: the buttons beside it come along, and nothing is pressed. Turn on the screen reader of Android once: it says the name of every button and whether it is on.
3. **Sound.** Play a video on the PC. Turn sound off and on in the toolbar. Connect headphones to the phone and pull them out again: it is silent then, and the toolbar shows that.
   If the PC has a virtual microphone, the phone asks once whether programs on the PC may hear it. Say yes and record a sentence with a program on the PC. The green dot on the phone is there meanwhile. Leave NodeDesk on the phone: the PC has its own microphone back. Return: it hears the phone again. While it is on, speak into the phone's own keyboard: write down whether the text arrives. Tap the dot and **Turn off**, and connect again: it stays off.
4. **Text and files.** Copy text on the PC and paste it on the phone, then the other way round. Do the same with a screenshot, also between two PCs. Turn **Share the clipboard** off on one of them: nothing goes over any more. Turn it on again. Send a photo and a large video from the phone while a film plays on the PC. Copy two files on the PC and save them on the phone. Cancel once. Click on the message of Windows about the files: it names the phone, and the Downloads folder opens. Open what arrived. In the PC app, drop a file on the picture of another PC: a line says once that this works. **Open folder** in the window opens the Downloads folder.
5. **Another network.** Turn off Wi-Fi on the phone while connected. The picture comes back within some seconds. End, and connect again over mobile data. If the PC hears the phone, say nothing for ten seconds and then something softly: the recording on the PC has the first word.
6. **Closed lid.** Plug the laptop in, close the lid, wait five minutes, connect. Then open the lid while connected. Do it once with a monitor and once without.
7. **Lock.** Lock Windows while connected. The phone says so. Unlock at the PC, and the picture returns.
8. **Restart.** Restart the PC and sign in. NodeDesk runs next to the clock without being opened. Connect.
9. **Signing in.** Stop halfway once on each device: close the page of Google, and refuse the permission. Sign out and in again. Sign in with another account on the phone: the two devices do not see each other any more. Each time, the app says what to do.
10. **Take access away.** Remove the phone on the PC while it is connected. The connection ends at once, and the phone says that it was removed. Sign in there again. Then try **Allow connections to this PC** off and on.
11. **Two PCs.** Repeat steps 1, 2 and 4 with a second PC instead of the phone. The pointer there goes straight to the place where your own mouse is. Try keyboard shortcuts such as Alt+Tab.
12. **Update.** Let both devices install a newer version. The phone shows a dot at the button for the settings and offers it there, and asks once for the permission of Android. Connect to a PC while it loads: loading stops, and goes on afterwards. The PC is still in the phone's list and connects.
13. **AI helper.** Turn it on at the PC with a key of your own. Close everything private first. Ask it for something harmless, for example to open the calculator and work out 12 × 7. In the middle of a second task click somewhere yourself, let it go on, and then press **Stop**. Ask it to send a mail to yourself: it has to ask before it sends. Write down what it cost and whether it was right.
14. **Programs that run as administrator.** Connect and open the Task Manager on the PC. A click in it does nothing, and your device says why. At the PC, turn on **Settings → Control programs that run as administrator**, connect again and click in the Task Manager: now it works, also with the keyboard. Let the AI helper try the same: it does not get in. Turn it off again.
15. **Files without a screen.** Both PCs need a version that can do it. Drop a folder with 1,000 small files on the other PC in the list, and then a film of 1 GB. Everything has to arrive once and whole.
    - Close the window of NodeDesk on both PCs while the film is on its way, and leave them alone until the screens are dark.
    - Turn off Wi-Fi on one of them for a minute. The film goes on by itself, and not from the beginning. Do the same by ending NodeDesk in the middle and starting it again.
    - Send something to a PC that is turned off, and turn it on later. It arrives without anybody doing anything.
    - Cancel once on each side. What was complete stays in Downloads, and nothing else.
    - Send a photo from the phone to a PC in the list, without opening the PC. Do it again from the gallery, with **Share**.
    - Send a film from a PC to the phone while NodeDesk is closed there. Open NodeDesk on the phone: it begins. Then leave the app and turn the screen off. A message says when it is there, and the gallery has the film.
    - Look at the screen of a PC with the phone while the PC receives a film: the picture stays smooth.
    - Windows shows one message for each delivery, with the name of the sender. A click on it opens the folder with the new files marked.
    - Write down how fast it was. The log of the PC says it.
16. **Very large files.** Both PCs in the same Wi-Fi, better with a cable. Send a folder of 50 GB or more that also exists somewhere else.
    - Press the pause sign in the middle. Send something small to the same PC: it arrives. Press **Go on**: the large one continues where it was. Do it once more and restart the PC while it is paused.
    - At the end the other PC reads everything again. The list then says **checked**.
    - Put one of the PCs into another network, such as the hotspot of a phone, and send more than 10 GB. If there is no direct way, NodeDesk says so after about 20 seconds and offers **Send anyway**.
17. **The new things of 2.1,** with two PCs that both have it.
    - Copy a folder with some files on each of the two PCs and paste it into a folder of the other one. Do the same with one file of 2 GB, and cancel it in the window of Windows. Copy something else meanwhile: what is being pasted goes on.
    - Right-click three files, choose **Show more options** and send them to the other PC. They arrive as one delivery. Quit NodeDesk and do it again.
    - Put a PC to sleep to which this device was connected before, wait a minute and open it. Write down which PC it is, whether it was in Wi-Fi or on a cable, and whether it woke up.
    - Choose **Black screen there** and look at the other PC. Press a key there. Do it once more and leave: its screen comes back.
    - On the phone, choose the see-through keyboard and write a sentence with large letters, signs and an accent, upright and lying.
18. **Several PCs on the phone,** with two PCs and 2.6.0 on the phone.
    - Open one, tap the button with its name, choose **Open another PC** and open the second one. Swipe on the button ten times. Write down whether the picture comes at once, and whether anything is stuck.
    - Zoom in on one PC, go to the other one and back: the same place is there.
    - Speak while you go from one to the other. Only the PC that you see hears you.
    - Put the PC that you do not see to sleep. Nothing happens until you go there.
19. **The new bar and the clipboard,** with two PCs and 2.7.0 on both.
    - Open one PC and press the plus. The other one is there if it is online, and one click opens it.
    - Copy a screenshot, a photo in the Explorer and a text on one PC, then do the same on the other. Look at the clipboard after each and paste it.
    - Turn the microphone on under **Sound**. The button shows it, and people in a call hear you.

20. **A bad network,** with 2.8.0 on both devices.
    - Go so far from the Wi-Fi that the signal is weak, open the other PC, scroll a long page and play a film. Do it once more over mobile data.
    - The log file of the PC says after each connection how many packets were lost, and whether the way was direct.

21. **The direct way,** with 2.9.0 on both PCs in the same Wi-Fi.
    - Open the other PC, wait 15 seconds and press the three dots. The last line says whether the connection is direct.
    - If it is not, look into the log file of the PC that is controlled. The line that begins with "No direct way after" says what both sides know. Do it once more with the VPN off, if one is on.

22. **Both sides in one window,** with 2.10.0 on both PCs.
    - Press the button with the folder on the card of the other PC. Its folders are there after a moment, beside those of this PC.
    - Copy a folder in each direction. Both land in Downloads, and nothing is missing where they came from.
    - Lock the other PC and open another folder of it. The page says that it is locked.

23. **A screen that fits,** with 2.18.0 on the PC and on the phone.
    - Open some windows on the PC. On the phone choose **Fit to this phone** in the menu. Turn the phone, and unfold it if it can. Write down which part of the phone stays black, and whether text can be read without zooming.
    - Turn it off. The size, the text and the windows are as before. Turn it on, end the connection and wait for a minute: the same.
    - Turn off Wi-Fi on the phone for ten seconds. The screen of the PC does not jump.

**Sleep while files move.** Both PCs stay awake until 60 seconds after the last byte, and the display may go dark. Windows sets limits that NodeDesk cannot change: on battery, newer laptops end this wish 5 minutes after their usual time to sleep, and a closed lid or the power button ends it always. The file then waits and goes on when the PC wakes. Nobody has tried this on a real laptop yet, so do it once on battery.

For voice control, follow [its guide](voice.md) with a real headset: start, list and switch windows, cancel and save a note, pause, stop by voice.

Write each result into the table below with the date, version, devices, network and what you saw. Leave out names, addresses and pictures of private content.

## Results

### 2 January 2027, version 2.28.0: the new start page

- **With a pretended PC** in a hidden browser: the start page in 26 states and in windows from 320 to 1920 wide, with letters at 200 %, and all other pages because they have the new colours too. Looked at: cut and pale text, names of buttons, the way through the page with the keyboard alone. Found and repaired: a long name in the menu of the plus could not be read whole.
- **Compared** with the picture of the design kit at 1536 x 1024. Different on purpose: the line for news, **Sent and received** and the row of this PC stay, and the row is called **Other devices** when a phone is in it.
- **466 tests** of the pages. New: cards and the closed row, search behind it, one button for each thing on a card, the plus, the account.
- **Not tried:** the page with the real devices of an account.


### 2 January 2027, version 2.27.0: a Wi-Fi that stays awake

- **Where the time goes:** see [the time on the way](networking.md#the-time-on-the-way). The first guess, a Wi-Fi that sleeps, was wrong for the slow connection that was looked at: the two laptops were in different networks. The mode stays, because it costs little.
- **In pretended networks** (`crates/host/tests/bad.rs`, `USUAL=1` shows how it was). At home a click is seen after 19 ms. If the cards sleep for 20 ms in between, after 40. With a film on the screen the slowest 1 of 20 clicks took 48 to 56 ms on a good Wi-Fi, now 44, and with 1 % lost 70 to 78, now 64. On a page that stands still precise timers change nothing.
- **The mode of Windows** turns on without administrator, stays while one of two needs it, and is off afterwards. A test of `crates/controls` looks at that on the real card.
- **Not tried:** two real laptops, one of them on battery, and a real phone. The laptop of the trial is plugged in, and its Wi-Fi never sleeps then.
- `show::tests::a_decoder_that_keeps_pictures_gets_three_pushes` failed once while the PC was busy and worked nine times afterwards. It allows 40 ms.

### 2 January 2027, version 2.26.0: the exact shape of the phone

On the owner's laptop, with the lid closed and no monitor, Windows 11 build 26300. [`shape`](../crates/host/examples/shape.rs) does there what a visit of a phone does. The sizes are those of real phones, but no real phone was used.

| Phone | Screen of the PC | Scaling | Until it has that shape, the first time and later |
|---|---|---|---|
| On its side (2712 x 1220) | 2000 x 900 | 150 % | 0.5 to 2.6 s, then 0.12 to 0.15 s |
| Upright (1220 x 2712) | 900 x 2000 | 150 % | 0.13 to 0.16 s |
| Foldable phone, open (2184 x 1968) | 1558 x 1404 | 150 % | 0.8 to 1.2 s |

- **The picture is sent as it is,** not made smaller. The first one comes 1.0 to 1.9 seconds after the change.
- **Afterwards** the screen has 1920 x 1080 again.
- **An update from 2.25.0:** the new guard was put over the published one. The driver is replaced, and the screen comes back by itself and learns the shape.
- **With the guard of 2.25.0** the screen takes the nearest size. The first try waits 2 seconds, and from then on for ten minutes nothing waits. Before this was mended, every turn of the phone took 2 seconds longer.
- **The trial of the phone app** ([`try.sh`](../apps/android/try.sh)): all 42 steps on a simulated phone. The first run found a mistake: who changed from "With the lid closed" to "Always" got the old shape back at once. It is mended and has a test.
- **The published version on the owner's laptop**: it updated itself after about 25 minutes, and its own part for the screen does the shapes. One thing was wrong: a screen saver that began with the lid open goes on behind the closed lid, and while one runs Windows lets nobody change a screen, so the screen kept its usual shape. Mended after 2.26.0: the shape waits up to 2 s for the end of the screen saver. Tried once with a real one (right after 0.6 s). One that is started by a program has no window there and does not end, so it is no good for trials.
- **Somebody opened the lid** of the laptop while the virtual screen was on and no device was connected. NodeDesk took the virtual screen away by itself within a few seconds, and the built-in screen had its 2880 x 1800 again. After that `shape` left the real screen as it was.
- **Not tried yet:** a real phone in the hand, a real foldable phone, and opening the lid while a phone is connected.

### 2 January 2027, version 2.25.0: the lid is closed

All on the owner's laptop, with the lid closed and no monitor, Windows 11 build 26300.

| | Before | Now |
|---|---|---|
| Pictures a second of a window that moves all the time | 12.8 to 13.2 | 59.6 to 60.1, in four runs of 8 to 10 seconds |
| A picture is ready after Windows drew it, in the middle | not written down | 8 to 10 ms |
| A key is pressed, and a new picture leaves the PC | 54 to 60 ms, with a real phone | 21 ms, with a test viewer on the same PC |
| Opening the screen for a device | 5.7 s, once; often about 1 s | 0.75 to 0.77 s |

- **Setting up:** the guard made its certificate, signed the driver and gave it to Windows without a question. Of the certificate there is one copy each among the trusted roots and publishers, and no key anywhere.
- **The screen comes by itself** 0.6 seconds after NodeDesk asked, and 0.9 seconds after it began to look.
- **An update of NodeDesk:** the program that asked for the screen was ended and another one started. The screen stayed and was still there more than a minute later.
- **Turning the guard off** took 1.1 seconds and left nothing: no certificate, no driver, no device, no folder. Turning it on again took 3.4 seconds, and the screen came back by itself within 15 seconds. The first try of this found a mistake: without any screen Windows answers a question with an error, and NodeDesk then did nothing.
- **The owner's phone in use,** before the release but with the screen of this version, while the laptop was building: 708 clicks and keys, a new picture left after 24 ms (54 to 60 in the morning) and was shown after 94 ms (150 to 159), with a trip of 35 ms (20 to 22).
- **Without a service that helps:** in one try the driver could not be set up. NodeDesk said so and went on as before.
- **Not tried yet:** opening the lid meanwhile, a monitor that is turned on meanwhile, the sign-in screen after a restart, other PCs and Windows 10.

### 2 January 2027, version 2.24.0: files over a Wi-Fi

- **Before, between two real laptops (2.23.0 and older):** three files of 400 MB over the Wi-Fi at home, direct, 26 to 37 MB a second with everything, and about 45 while the bytes travel.
- **After, with 2.24.0 on the sending laptop:** two files of 400 MB one and a half hours later in the same Wi-Fi, 62 and 69 MB a second with everything, 81 and 91 while the bytes travel. One lost 1 % of its packets, the other none. So a part of the gain may come from a quieter network at that hour.
- **Pretended networks that can carry a known amount,** 300 MB each, in a build as for a release. "Used" is the part of what the network can carry:

| Network | 2.23.0 | 2.24.0 | Used now |
|---|---|---|---|
| Wi-Fi, 500 Mbit/s, calm | 59 MB/s | 59 MB/s | 95 % |
| The same, loses 1 in 100 packets | 4 MB/s | 58 MB/s | 94 % |
| Wi-Fi, 800 Mbit/s, pauses, loses 2 in 1,000 | 8 MB/s | 79 MB/s | 91 % |
| Cable, 940 Mbit/s | 108 MB/s | 109 MB/s | 93 % |

- **A network that breaks off:** 2 GB over the restless Wi-Fi, which was gone four times for 43 seconds in all. The file went on by itself each time and was the same at the end.
- **Not tried yet:** a real cable, 100 GB, and a phone.

### 2 January 2027, version 2.23.0: control from a browser

- **In a real browser on one laptop, with a pretended PC:** signing in, the list, the picture, a click, typed text, Enter, the wheel, going back to the list, signing out, and a PC that disappears, which the page said after 14 seconds. The direct way was there after 2 seconds each time and brought 28 to 30 pictures a second, which is all that the pretended PC draws. Over the forwarding server it were 4.
- **A look for weak places** found no way in for a stranger, but the PC had trusted the page to leave out files and the microphone. Now the PC refuses them itself. Before that, a test with a browser that claims everything saved a file on the PC. An entry that somebody took away is noticed in half a minute instead of five.
- **With the real screen of a laptop,** made by its graphics card and shown in a browser on the same laptop: direct after 2 seconds and 11.5 pictures a second, nothing lost. The lid was closed, and Windows draws only about 13 times a second then.
- **Automatic tests:** 459 tests of the pages, 45 of the browser page, 114 of the app's own part and 163 of the PC's side, all good. All 42 steps on the simulated phone worked too, and the finished Windows program was started.
- **The public page** opens, and Google accepts it and refuses the same question from another website.
- **Not tried yet:** two devices, signing in at the real Google, other browsers, sound and the clipboard in the browser, and hours of use.

### 1 January 2027, version 2.22.0

**Reach a PC that is locked, or that has just started again.**

- **Automatic tests:** 457 tests of the pages, 114 of the app's own part, 6 of the new service, 12 of the part that looks at the lock screen, 11 of the part for administrator programs, 32 of the account and 158 of the PC's side, all good. New ones: only people in the list get in, a silent visitor has to go, the kept data belongs to one person, and a browser may do less than a device.
- **A look for weak places** before it was finished found ten. Nine are closed, and [the contract](one-app.md) names what is left.
- **On a real laptop, with the lid closed:** the service was turned on, a viewer of a pretended account connected, the laptop was locked, and the service was turned off again. The viewer stayed connected and saw the lock screen with its picture and name, keys arrived there, and nothing of the service was left behind. Two things were not right:
  - For eight seconds there was no picture. A locked PC first shows a clock, which is an ordinary window, and behind a closed lid the screen is off. Now NodeDesk gets past it by itself. On the real lock screen the picture came after one to two seconds.
  - The field for the PIN was not there. Windows had chosen the face of the person, and behind a closed lid the camera sees nobody. Now the part that looks at the lock screen picks the PIN, or the password if there is no PIN, when no field has come after about a second.
- **The same laptop once more with both changes:** the field for the PIN came by itself, about two seconds after the picture. One digit was typed, it was seen as a dot, and it was deleted again. After half a minute Windows went back to the clock, and the picture and the field were there again about two seconds later. Afterwards nothing of the service was left.
- **With the real phone:** the owner opened the locked laptop from their phone, typed the PIN and was in. The laptop had updated itself to 2.22.0 and set up the service by itself.
- **Not tried yet:** the sign-in screen after a restart, and a PC with several people.

### 1 January 2027, version 2.21.0

**The microphone and programs that run as administrator are on by themselves.**

- **Automatic tests:** 456 tests of the pages and 114 of the app's own part, all good. New ones: the microphone is on when a PC is opened, a PC where somebody turned it off stays off and the others do not, nothing is opened for a PC that cannot hear it, and no error appears by itself. For the administrator part: Windows is asked only while somebody has the page in front, only once, and a refusal says where the switch is.
- **Not tried yet:** the question of Windows on a PC where it really asks, and both between two real PCs.

### 1 January 2027, version 2.20.0

**The direct way is found again, and how much a copy is.**

- **The cause of slow connections between two own PCs.** A test over the real internet showed that a device knew its public address for about three seconds after the start and then lost it: the near forwarding server does not answer how the internet sees a device, and the others were taken out of the list. Without that address no direct way through a router can be found. The same test now keeps the address for the whole time.
- **Asking again:** a server of another place is asked for a moment when nobody knows the address or a device waits for a direct way. Tried over the real internet: known again after about three seconds each time, and the near server stayed in use without a break.
- **Automatic tests:** those of the connection, of the PC, of the viewer and of the phone's engine, and 447 tests of the pages, all good.
- **Not tried yet:** two real PCs of the owner with this version.

### 1 January 2027, version 2.19.0

**Windows of their own, and shortcuts for going from one PC to another.**

- **Automatic tests:** those of the PC app, of its pages, of the engine and of the phone app, all good.
- **The real PC app with two pretended PCs**, out of sight on the same laptop: a tab became a window in 0.3 seconds, with a picture after 0.5, and a tab again in 0.2, each without a new connection. Pulling a tab out, both pictures moving at once, keys only to the PC of that window, closing one window, closing the window with the tabs, the remembered places, and the setting that opens every PC in a window. Ctrl+Alt+1 connected to a PC in a window of its own, and Ctrl+Alt+2 there led to the tab of the other one. Two mistakes were found and corrected: a quick pull did not count, and a connection was cut when the window with the tabs had to open anew.
- **On a simulated phone** with Android 16: all 42 steps of `try.sh`. New is a gesture that leads to a certain PC.

Not tried yet: the names in the real taskbar and in Alt+Tab, two monitors, whether the clipboard and the microphone follow when a person changes between real windows, and the new phone page on a real phone.

### 1 January 2027, version 2.18.0

**The screen of the PC fits the phone.**

- **On a real laptop** with Windows 11 and 2560 x 1440 at 125 percent: another size, turned upright, and back, with scaling and windows, in the ignored test of `crates/controls/src/fit.rs`. The program was also ended in the middle (`cargo run --example fit`): the screen had its own size again after 0.06 seconds, and its scaling too.
- **Whole connections** between pretended devices: turning, choosing by hand, another screen, a size that Windows refuses, a second device, and a lost connection.
- **On simulated phones** with the pretended PC: unfolded, turned, and folded on a simulated foldable phone, where the picture fills nearly everything. All 41 steps of `try.sh` worked in one run. New is the screen that takes the shape of the phone. Its first runs found that the menu closed while a person was still trying sizes; that page stays open now.

Not tried yet: the phone and the real PC together, a real foldable phone, and a PC with two monitors.

### 1 January 2027, version 2.17.0

**A PC that cannot hear yet, and a foldable phone that is half open.**

- **Automatic tests:** those of the phone app, of the PC app and of its pages, all good.
- **On a simulated foldable phone**, half open with the fold lying across: the keys, moving and tapping on the touchpad, tapping the picture in **Touch**, hiding the keyboard, the menu, the sound check, the cards of the open PCs and the AI helper. Closing the phone, opening it halfway and opening it fully keeps the connection.
- **The button Set it up** on the picture and in the menu, up to "Office hears you.", with the pretended PC. The new line on the first page of the PC app in all sizes.
- **The trial** ([`try.sh`](../apps/android/try.sh)) on a simulated phone with Android 16: all 40 steps.

Not tried yet: a real foldable phone, and a real PC that has no virtual microphone.

### 31 December 2026, a simulated foldable phone (after 2.16.0)

**NodeDesk on a foldable phone** with Android 16 (cover screen 1080 x 2092, inner screen 2208 x 1840), with the pretended PC.

- **Looked at**, folded and open, each upright and on its side: signing in, the list of PCs, the first page of the settings, controlling a PC, the phone's keyboard, the menu, the sound check, the cards of the open PCs and Speak to type. The see-through keyboard only open, and half open only controlling a PC.
- **Folding and unfolding** keeps the page and the connection. Unfolding keeps the keyboard open, and folding closes it.
- **Corrected:** in the menu, **End connection** was cut off or out of sight. It always stays at the bottom now. A wide menu has three columns.

Not tried yet: a real foldable phone. Half open, NodeDesk looked the same as open then.

### 31 December 2026, version 2.16.0

**The same settings on all devices**, kept in the Google account of the person.

- **Automatic tests:** those of the account with a program that pretends to be Google (two devices that change something at the same time, a damaged file, a file that is too large, turning it off, signing out), of the engine's part for the phone, of the phone app, of the PC app and of its pages, all good.
- **Two copies of the real Windows app** with the pretended Google: the second one takes over the settings when it signs in, the first one gets what only the second one had, later changes come back, and a copy that is turned off keeps its own.
- **Looked at** the new switch on both, and at the menu **More** with shortcuts from a phone.
- **The trial** ([`try.sh`](../apps/android/try.sh)) on a simulated phone with Android 16: all 40 steps. The new one takes over a shortcut of another phone and turns the sharing off and on.

Not tried yet: the real Google, and two real devices.

### 31 December 2026, version 2.15.0

**Four small functions:** less data on mobile networks, a light look, a report, and connected devices directly in the menu of files.

- **Automatic tests:** those of the PC app, of its pages and of the phone app, and Android's own check, all good. The colours of the light look are tested for contrast like the dark ones. The menu of files is tested with the real one of Windows 11.
- **Looked at** the light pages of the phone and at the settings of the PC app. The page of a PC stays dark.
- **The trial** ([`try.sh`](../apps/android/try.sh)) on a simulated phone with Android 16: all 39 steps. The new one sends a report and turns the pages light.

Not tried yet: a real phone, a real mobile network, and the menu of files while a real device is connected.

### 31 December 2026, version 2.14.0

**A simpler phone app:** one short list of PCs, small titles, and the settings as a short menu. On a simulated phone with Android 16.

- **Looked at every page** upright, the first page and the settings also on the side and with letters twice as large.
- **The trial** ([`try.sh`](../apps/android/try.sh)): all 38 steps in one run.
- **From version to version** ([`try-update.sh`](../apps/android/try-update.sh)): all 8 steps. It now goes through the dot at the settings, because the first page has no card for this any more.
- **Automatic tests:** those of the phone app and Android's own check, all good.

Not tried yet: a real phone. Nothing has changed on the PC.

### 31 December 2026, version 2.13.0

**Get files:** one click brings what is marked on the other PC. On one Windows 11 PC.

- **A real window of the Explorer:** the marked file was found, with an umlaut and a space in its name. The desktop can be asked too.
- **Two devices with a pretended Google account:** a folder and a file arrived whole. Nothing came from a locked PC, from the folder with NodeDesk's own data, or if nothing was marked.
- **Automatic tests:** those of all parts that changed, 411 of the window of the PC app, all good.

Not tried yet: two real PCs, a window with several tabs, and Windows 10.

### 31 December 2026, version 2.12.0

A microphone for every PC, and speech that the PC turns into text. On a simulated phone with Android 16 and one Windows 11 PC. Nobody spoke, all voices came from a computer.

- **The whole way of the voice:** the phone app with its real engine, a pretended Google account and a pretended PC with the real program for speech. Three sentences with pauses of 5 and 8 seconds were typed word for word, each once, with 30 seconds of speech in one go. The last words came 66 ms after the end.
- **Compared before,** with the same recordings: this program got 11.5 % of the words wrong, the speech service of the simulated phone 23.3 %.
- **Speed:** ready after 0.23 seconds, first words 1.7 seconds after somebody begins. 68 seconds of sound take 13 seconds of work.
- **The files of the cable** have valid signatures and are the ones that NodeDesk expects.
- **The trial** ([`try.sh`](../apps/android/try.sh)): all 38 steps in one run. The new one takes a PC without a virtual microphone, dictates to it, lets it fail so that the phone goes on, and sets up the microphone.
- **Automatic tests:** those of all parts, 410 of the window of the PC app, all good.

Not tried yet: setting up the cable, because the owner's laptop has one already. So nobody knows yet whether a PC needs a restart afterwards. Also a real voice on a real phone, and Windows 10.

### 31 December 2026, version 2.11.0

Speak to type, the first page and the sound check of the phone app, on a simulated phone with Android 16. Nobody spoke into a real phone.

- **Three sentences with pauses of 5 and 8 seconds,** a computer voice and the real speech service of Android: all three were typed, the service was started once, and the bar stayed as it was.
- **The second way,** for a service that ends after each sentence: the sentences were typed as well. In one try a word was lost where one start ended and the next began.
- Found and repaired: a service that says the whole sentence first and then ends with nothing made NodeDesk forget the sentence. That could also happen in older versions.
- **The trial** ([`try.sh`](../apps/android/try.sh)): all 37 steps, the last four in a second run after the trial itself was corrected.
- **Automatic tests:** those of the phone app and 407 of the window of the PC app, all good. The Windows app only has a new number.

Not tried yet: a real voice, and whether the speech service of the owner's phone beeps at the beginning.

### 31 December 2026, version 2.10.0

The folders of two PCs side by side, on one Windows 11 PC with two real copies of the app, a pretended Google account and a direct connection. Both copies have the disks of the same PC.

- The places and disks of the other copy came after 0.3 seconds, and a system folder with about 4,900 things in it after 0.1 seconds.
- A file came from the other copy and is the same as the original. A folder with 206 files went there, and each one was read again and is the same.
- A hidden folder is not shown, and nobody gets into it by its name either.
- The second copy without a screen of its own counts as locked and showed nothing. When the second copy was gone, the page said so.
- Found by this trial and repaired: folders that Windows marks as part of the system, but shows in its own file window, were missing.

The same day between two real laptops in one home, both with the published version, which they had installed by themselves:

- As long as the other laptop had 2.9.0, the page said that it is older. After its update the folders appeared.
- A folder of 40 MB went there in 4 seconds, directly. Two folders with 5 files and 100 MB came back, and what was sent before is still the same. A folder with a name that was taken got a new name.

Not tried yet: two PCs in two networks, a PC that is locked by a person, and Windows 10.

### 30 December 2026, version 2.9.0

New is what happens when two devices find no direct way. The log of one of the owner's laptops showed connections from another one in the same home that went through a forwarding server from beginning to end, up to 78 minutes, although the library looks for a direct way every minute. So something lasting was in the way. The reason is not known yet. A look at this laptop afterwards found nothing: no VPN was on, UDP worked, and its router always gave the same way out. The other laptop could not be looked at.

- **Looking more often.** With two devices that can only reach each other through a real server on the internet, there were 3 looks in 30 seconds. Before, there was one a minute.
- **The reason.** [`bad.rs`](../crates/host/tests/bad.rs) puts a pretended line with a server in between a real host and a real viewer. After 10 seconds both sides know that there is no direct way, and the log of the PC says what both know about their networks.
- **The size of the picture.** On a link that is slow for half a minute and quick for a minute, again and again for half an hour, the picture changed its size 9 times. Before, it was about 40 times.
- **Automatic tests:** 348 of the crates that changed, 59 of the core of the phone app, 103 of the native half and 397 of the window, all good, and those of the phone app too.

Not tried: two real PCs. The first connection between them with 2.9.0 on both writes the reason into the log.

### 30 December 2026, version 2.8.0

New is what happens on a bad network. [`bad.rs`](../crates/host/tests/bad.rs) puts a pretended line between the real host and the real viewer, below everything else, and a pretended screen that keeps to the rate. A film was on the screen for 24 seconds, and somebody clicked about twice a second. "Click" is the time until it was seen, the middle one and the one that only 5 of 100 were slower than. The first number of each pair is 2.7.0, the second 2.8.0.

| Line | Click, middle | Click, 95 of 100 | Data for the picture | Pauses over 150 ms |
|---|---|---|---|---|
| Good Wi-Fi, 50 Mbit/s | 36 / 39 ms | 51 / 58 ms | 16.0 / 16.0 Mbit/s | 0 / 0 |
| 30 Mbit/s, 1 % lost | 98 / 59 ms | 239 / 69 ms | 4.8 / 16.0 Mbit/s | 0 / 0 |
| 30 Mbit/s, 3 % lost | 84 / 59 ms | 200 / 76 ms | 2.5 / 15.9 Mbit/s | 0 / 0 |
| 30 Mbit/s, 5 % lost | 80 / 61 ms | 172 / 85 ms | 1.6 / 16.0 Mbit/s | 1 / 0 |
| Mobile, 10 Mbit/s, 2 % lost | 139 / 129 ms | 297 / 210 ms | 1.0 / 6.5 Mbit/s | 13 / 0 |
| Far, 130 ms there and back, 1 % lost | 202 / 179 ms | 461 / 224 ms | 0.8 / 12.6 Mbit/s | 22 / 11 |
| Slow, 2 Mbit/s, 2 % lost | 132 / 140 ms | 204 / 196 ms | 1.0 / 1.2 Mbit/s | 6 / 1 |
| Breaks of 0.4 s | 66 / 63 ms | 508 / 397 ms | 12.3 / 13.6 Mbit/s | 3 / 3 |
| Suddenly 1.5 Mbit/s | 79 / 85 ms | 247 / 161 ms | 6.6 / 7.3 Mbit/s | 6 / 4 |
| Server that throws away what is too much | 196 / 184 ms | 295 / 282 ms | 1.5 / 1.1 Mbit/s | 18 / 1 |

- **Three things were tried and left out.** The newer rule for the speed that the library has (BBR3) gave slower clicks and more pauses. Smaller pictures after a pause broke five tests about sharpness. And with the new rule also behind a forwarding server, there were 45 pauses in place of 18, so there the usual rule stays.
- **H.265 is not worth it now.** The two graphics chips of one laptop encoded a scrolled page and a film with both (`ffmpeg`, settings for little delay, compared at the same quality). H.265 needed 2 % less data for the page and 20 % less for the film on the NVIDIA chip, and 30 % and 17 % less on the Intel chip. It would need hardware for it on both devices and a second way through everything that handles pictures.
- **Automatic tests:** 400 of the crates, 103 of the native half and 396 of the window, all good.

Not tried: real bad networks, and two real devices.

### 30 December 2026, version 2.7.0

New are a slimmer bar over the picture of another PC, a list for opening one more PC, and a view of the clipboard with previews and sizes.

- **Automatic tests:** 396 of the window, 103 of its native half and 65 of `crates/controls`, all good. The check with the real clipboard of Windows ran on a desktop of its own.
- **Every page with the new bar** was opened with a pretended PC in windows from 720 × 520 to 1600 × 1000, also with letters twice as large. Nothing was cut off, every button had a name, and the Tab key reached everything.
- This showed that the list behind the plus closed by itself when the picture of a new PC came. That is corrected and has a test.

Not tried: two real PCs, and copied pictures between them.

### 30 December 2026, version 2.6.0

New are several PCs that are open on the phone at the same time.

- **On a simulated phone** with Android 16, with the real engine and two pretended PCs ([`pc.rs`](../crates/host/examples/pc.rs)) on the same computer:
    - Going to the other PC took 0.24 to 0.59 seconds until its first picture, 0.43 on average in ten tries. Opening a PC for the first time took 0.6 to 1.3 seconds.
    - Only the PC in front had the microphone.
    - A PC that ended the connection while the other one was in front disturbed nobody. The phone said it when somebody went there, and **Try again** opened it.
    - When the app was left, the PC behind was let go within three seconds and the one in front stayed. A tap on the card opened the other one again.
    - The pages were looked at upright, lying and with letters twice as large.
    - `try.sh` with its 37 steps, three of them new for this: 36 worked in one run. The last one stopped because the script itself confused two words, and worked in a second run after that was corrected.
- **Automatic tests:** 59 of the engine's part for the phone and 398 of the phone app, 21 of them new for this. In one of them, two real PCs of the engine are open at once.

This also showed that pictures that somebody copied on a PC had not reached the phone since files got a way of their own. That is corrected.

Not tried: a real phone and two real PCs.

### 30 December 2026, version 2.5.0

New are files from a PC to the phone, NodeDesk in the share menu of the phone, and files that go on when the phone app is left.

- **On a simulated phone** with Android 16, with the real engine and a pretended PC ([`office.rs`](../crates/files/examples/office.rs)):
    - Files began to arrive 1.4 seconds after NodeDesk was opened on the phone. A folder with another one in it arrived whole.
    - 500 MB arrived in 23 seconds while the app was left after 3 of them. The message showed how far it was, and then that everything was there. The file was the same.
    - A phone with too little room said so at once, on both sides.
    - A picture went from the gallery to the PC with the real share menu, with NodeDesk closed before. It took about a second. In one of three tries the Wi-Fi of the simulated phone broke off, and the picture was there after 21 seconds.
    - The first try showed that Android does not notice new files by itself, so the gallery would have missed them. Now NodeDesk tells it.
- **Automatic tests:** the engine, 57 of the phone's part, 377 of the phone app, 394 of the pages of the Windows app and 102 of its other half.

Not tried: a real phone, the real Windows app as the other side, older versions of Android, and phones that close apps in the background to save power.

### 29 December 2026, version 2.1.0

New are files that are pasted from PC to PC, sending with a right-click, waking a sleeping PC, a black screen on the other PC, and the see-through keyboard of the phone.

- **The black screen** on a real laptop with Windows 11: Windows held it for ten seconds and gave it back. The picture that NodeDesk reads stayed the same meanwhile.
- **The real Windows app**, in two copies on the same laptop, out of sight in a window station of their own:
    - It was started three times at once with a file each, as Windows does it for the entry in its menu. The three starts were over after 0.2 seconds. After 1.8 seconds two files and a folder were in the Downloads folder of the other copy, as one delivery with one message.
    - Files that were copied on a pretended PC could be pasted from the clipboard of the app.
- **Pasting files** with a real folder of Windows as the place, on a desktop of its own: a folder with a file of 3 MB and an empty one arrived whole. When the connection broke off in the middle, Windows said so, and what was copied later stayed on the clipboard.
- **Whole connections** between pretended devices: all 93 tests, among them pasting in both directions, the black screen and calling a PC that sleeps.
- **On a simulated phone** with Android 16 and a pretended PC, all 30 steps of `try.sh` worked in one run. New is the black screen.
- **The see-through keyboard** on the same simulated phone, by hand: small and large letters, a number, **é** after holding **e**, and Backspace reached the PC, and no key clicked on what lies behind it. The picture kept its size, upright and on the side. On the side, the letters were clear on a white window and on a dark one. Back closed the keyboard. Afterwards it got 17 automatic tests, and they found nothing.
- **Copied text that did not arrive** (issue 62). The owner copied a text on a laptop, and Ctrl+V on the PC that it controlled did not paste it. The real Windows app, out of sight and with a clipboard of its own, showed the same with a pretended PC in two cases: copied before the connection, and copied while the line was dead (the pretended PC was stopped for 15 seconds). With the fix both arrive, and what came from the PC does not go back to it. The rules of the clipboard have two new tests. The owner then copied the text again while connected, and it was pasted.
- **Copied pictures**, in the same way: a screenshot as the key PrtSc makes it, copied before the connection and while the line was dead, one as a plain bitmap, and a picture as browsers copy it. All arrived on the pretended PC with every pixel the same. A picture of 2560 x 1440 from there arrived here, also for programs that only know bitmaps, and did not go back. Text still worked afterwards. `pc.rs` can copy and take pictures for that.

Not tried: two real devices, pasting between two real PCs, waking a real PC, the entry in the menu of Windows by hand, the see-through keyboard with real fingers or a screen reader.

### 29 December 2026, version 2.0.0-preview.17

New are copied pictures, a silent PC, the size of the picture, keys and saved pictures under **More**, past connections, and the lock of the phone before a connection.

- **The real Windows app**, on a laptop with Windows 11 and out of sight in a window station of its own:
    - Two devices connected. Both stood under **Past connections**, one left, and its line said for how long. **Clear** left the one that was still there. Signing out deleted the file.
    - With a pretended PC in a tab, **200 %** made its picture three times as wide as **Whole picture**, and **Save a picture** put it into Downloads.
- **A silent PC** on the same laptop: the loudspeakers were off for two seconds, and a tone that a program played meanwhile still arrived at the viewer. Afterwards everything was as before. This test runs only when somebody asks for it, because it can be heard.
- **On a simulated phone** with Android 16 and a pretended PC, all 29 steps of `try.sh` worked: the first 28 in one run, the last four together in another one after a wrong name in the last step was corrected. New are a copied picture in both directions and the lock: a wrong PIN opened nothing.
- **Every page of the Windows app** was walked through with the Tab key alone in up to five sizes. That found mistakes, and they are repaired: with two PCs open, a line that went away gave the keyboard to the PC behind.
- **Copying and pasting between programs**, on the same laptop: all nine tests in [`crates/controls`](../crates/controls/tests/clipboard.rs) passed, on a desktop of their own with its own clipboard. They need an unlocked PC.

Not tried: two real devices, a real fingerprint, a real screen reader, a real touch screen. GitHub's own checks have not run for this version, because the account was locked on that day.

### 28 December 2026, version 2.0.0-preview.16

New are very large files: read again at the end, pause, and no slow detour without a question.

**11 GB in 303 files** (one of 8.6 GB, one of 2.7 GB, 300 pictures, an empty one) went between two copies of the real Windows app on one laptop with Windows 11, both out of sight in a window station of their own, with real connections and a real disk.

| | |
| --- | --- |
| Speed, app as it is published | 190 to 200 MB a second, all of it in 68 seconds |
| Reading everything again at the end | 8 seconds |
| **Pause** at 3 GB | Nothing moved any more, and a small file to the same PC went by |
| **Go on** | It went on at the same byte |
| **Pause**, both apps ended and started again | Still paused at 4 GB. **Go on** went on at the same byte |
| Afterwards | Every file is the same as the original, compared by another program as well |

- 10,000 small files took 44 seconds. Without reading them again it would have been 34.
- **On a simulated phone** with Android 16, **Pause**, **Go on** and **Send anyway** reached the engine, and all 26 steps of `try.sh` worked.
- **Signing out without internet**, on the same simulated phone with the pretended Google: the sentence was there after 4 seconds and again after a restart of the app. 3 seconds after the internet was back, the phone was off the list and the sentence gone.
- **Found in the trial itself:** a simulated phone that has run for hours is short of memory, freezes for up to 25 seconds and loses touches. Start it anew then.

Not tried: two real devices, Wi-Fi, a cable, a network that breaks off, and a connection without a direct way outside of the automatic tests.

### 28 December 2026, version 2.0.0-preview.15

The real Windows app, out of sight in a window station of its own, was the PC. Three pretended devices of the same account connected to it one after the other (`look.exe … --name <name> --blind`, which want no pictures, so nobody's screen was read).

- The window showed one name, two names and then "3 devices are connected to this PC", and Windows got one message for each of them.
- **Disconnect**, then one name: only that device left, and the others did not notice. **Disconnect all**: everybody left. Each heard `endedThere`.
- With only one device, the button was **End connection** as before.
- Eight viewers at the same time got pictures from the video hardware of the laptop, with made-up pages (a test of `crates/screen`).

Not tried: two real devices on one real PC.

### 28 December 2026, version 2.0.0-preview.14

New are tabs in the Windows app, and files that use the whole network while nobody looks at a screen.

- **The real Windows app with two pretended PCs**, on a laptop with Windows 11, in a part of Windows of its own without a screen, so the app was told that its window can be seen. Both PCs were connected at the same time. After changing the tab, a new picture of the other PC was there after 190 to 217 thousandths of a second. In 3 seconds the PC in front sent 90 pictures and the other one none.
- **What belongs to the tab in front:** a click, a letter and text that was copied on that PC. The PC behind got nothing, and what was copied there did not come over.
- **A PC that ended** showed so in its tab, and the other one went on. 5 seconds after it was started again it was connected by itself and showed its screen. Changing the tab in full screen, closing one tab and signing out with two open worked, too.
- **A look at every page** with one to three tabs, in five sizes up to letters at 200 %. **Found and repaired:** in a very narrow window, the tab in front could be out of sight, and the arrow keys lost their place between the start page and a PC.

**Files**, with two pretended PCs on the same laptop, real connections and a real disk:

| | Now | 2.0.0-preview.13 |
| --- | --- | --- |
| 1 GB while nobody looks at a screen | 175 to 176 MB a second | About 60 MB a second |
| 1 GB beside an open screen | 59 MB a second | Not measured |
| Pictures in 20 seconds beside a file | 1,206 | 1,200 to 1,205 |
| From a click to its picture beside a file, at worst | 17 thousandths of a second | 32 |

When somebody opens a screen in the middle of a file, the file is back at the slower rule after 0.3 to 0.4 seconds.

Not tried yet: tabs with two real PCs, Wi-Fi, and how fast files are between two real devices.

### 28 December 2026, version 2.0.0-preview.13

New is that the phone app says when there is a new version, loads it and installs it.

- **A simulated phone** with Android 16 and a pretended PC: all 26 steps of `apps/android/try.sh`. Two are new: nothing is loaded without a yes, and loading stops while a PC is open and goes on afterwards.
- **A look at every state** of the message there: 20 pictures, also with letters at 200 %, with the phone on its side, before signing in, and after a connection that ended because one side was too old.
- **From version to version** on the same phone, with `apps/android/try-update.sh` and copies of the released kind: 9.9.8 loaded 9.9.9 and installed it, and 9.9.9 did the same with 9.9.10. In between, the internet was gone and came back, the version was taken back while it loaded, and one byte of the file was wrong. It went on at the same byte, stopped, and deleted the file. Afterwards the person was still signed in.
- **Google's scan.** Google Play Protect did not know these copies and recommended to send them to Google. **More details → Install without scanning** goes on without that. Android itself did not ask anything more.
- **Android ends the app** at the moment in which it gets the permission to install. Seen with Android 16. The message is there again at the next start, and the text before that page of Android says so.
- **Found and repaired:** loading that had stopped because the phone was on mobile data for a moment did not go on when Wi-Fi was back.

Not tried yet: a real phone, and other makers' pages for installing, such as those of Xiaomi and Samsung.

### 28 December 2026, version 2.0.0-preview.12

New are files and folders without the screen of the other PC, and the new look of the Windows app with its settings.

- **The real app, twice on one laptop** with Windows 11, signed in with a pretended Google: a folder of 950 MB with 152 files, an empty folder and names in other scripts. In the middle, the receiving app was ended by force. The other one said that it waits. 6 seconds after the app was started again the folder went on from what was there, and in the end every file had the same content and time.
- **In the same trial:** the choosers of Windows for files, for folders and for the place of received files, picture and sound that are remembered for a PC, and the window of the other PC, whose picture came after less than a second.
- **A look at every page** in windows of many sizes, up to letters at 200 %, is part of the automatic tests now.
- **A simulated phone** with Android 16 and a pretended PC: all 24 steps of `apps/android/try.sh`, also sending files from the list and going on after a break.
- **Found and repaired:** a review that tried to break the new connection found eight mistakes. For example, another program that held our notes for a moment could cost the part that was there, and two PCs that save into the same folder deleted each other's unfinished files. Each has a test now. A phone missed a tap in the first half second after NodeDesk opened.

**Speed and memory**, with two pretended PCs on one laptop, real connections and a real disk. How it would be over Wi-Fi is not known.

| | New way | Way of 2.0.0-preview.11 |
| --- | --- | --- |
| 1 GB, four times | 55 to 61 MB a second, about 17 seconds | 68 to 71 MB a second, about 14 seconds |
| Memory of both PCs together, without the app's window | At most 17 MB, 9 MB before | At most 19 MB |
| From a click to its picture beside a file, three times | 14 to 16 thousandths of a second, at worst 32 | 16, at worst 47 |
| The same without a file | 16, at worst 48 | |
| Pictures in 20 seconds beside a file, 1,199 without one | 1,200 to 1,205 | 1,196 to 1,201 |

- **It is a little slower**, because every part is checked and written down, so that it can go on after a break. A normal Wi-Fi is slower than both.
- **After a break** a film went on less than half a second after connections were on again, with the 12 MB that were there. It also went on after the app was closed and started again on either side.
- **Sleep.** Both pretended PCs were told to stay awake about a tenth of a second after the start, and that they may sleep 60 seconds after the end.
- **A slow PC.** The tests of whole connections, with those for files, also passed with two and with four of the 20 processor cores. The tests for files alone also passed on one core that four other programs kept busy.

Not tried yet: two real devices, Wi-Fi, a connection through a forwarding server, a disk that is really full, sleep on battery, dropping files from the Explorer, a real touch screen, and everything else in step 15.

### 28 December 2026, version 2.0.0-preview.11

New are the faster taps, the new look of the phone app, its settings, own shortcuts and gestures, the keyboard that opens by itself, and the microphone that is on by itself.

- **Taps, with a pretended slow network at home.** With a decoder that holds one picture back, a tap showed after about 2.2 seconds in 2.0.0-preview.10. Now it is about 55 thousandths of a second, at worst 64. With a pretended mobile network it is just under a fifth of a second. Decoders that hold back two pictures or more and need long for each one are not faster than before.
- **A simulated phone** with Android 16, 1220 x 2712, and a pretended PC: first start and sign-in, the list at once at the second start, touchpad and touch, zoom, all gestures of the first settings, a shortcut of one's own on a gesture and on a button, every group of the settings, letters at 200 %, the phone upright and lying, files in both directions, leaving and coming back, and a PC that goes away and returns.
- **The keyboard that opens by itself** was tried there too: a tap in a pretended text field opens it, one touch closes it.
- **Found and repaired:** a real mouse at the phone hardly moved the pointer. After Shift on the phone's keyboard the letter stayed small, and Shift stayed down on the PC. A finger that came back after a swipe with three fingers clicked.
- **Not possible to try beforehand:** the update over 2.0.0-preview.10 on a phone, because only the workflow has the permanent key. Its saved settings were read by the new version without trouble.

Not tried yet: a real phone with its own decoder and keyboard, a real PC for F13 to F24 in a script and for changing the desktop, and a real voice.

### 28 December 2026, version 2.0.0-preview.10

New is the microphone of the phone for programs on the PC.

- **On a real laptop** with Windows 11 and a virtual cable: a computer voice went through NodeDesk's connection and came out of the virtual microphone. The other program that plays the room's sound into this cable was silent meanwhile. Afterwards everything was as before.
- **After a crash.** The part on the PC was ended by force while the voice was on. About 5 seconds later the laptop had its own microphone back and the other program its sound, without anybody doing anything.
- **Skydive** listened to the virtual microphone in the trial before and carried out two spoken orders of a computer voice. That was without NodeDesk's connection, see [the plan](phone-app.md#the-microphone-and-skydive).
- **A simulated phone** with Android 16 and a pretended PC: the button, the question of Android with **While using the app** and **Don't allow**, the sign on the picture, and turning it off with that sign or by leaving the app. The PC said each time whose microphone the programs hear.
- **Found and repaired:** if one program played into the cable several times, only one of its sounds came back.

Not tried yet: a real voice. The simulated phone has a broken sound card, so only silence came from its microphone. Also not tried: Skydive with a voice from the phone, starting Skydive from the phone, and a headset at the phone.

### 27 December 2026, version 2.0.0-preview.9

Easier to touch, tried with a simulated phone with Android 16 and a pretended PC that lists what it receives. Places, times and slips of the fingers were chosen at random, but not on the round button, which opens the toolbar.

- **Right-click.** Holding and a tap with two fingers were tried 20 times each in both modes, and holding on the touchpad 20 times more. Every one arrived once and nothing else did. In **Touch** it was exactly under the finger, in **Touchpad** the pointer did not move.
- **Hold, then drag** pressed the button where the finger had rested and let go at the end. Taps, double taps, scrolling and zooming work as before.
- **The button Right-click** counted for one tap in both modes. The round button showed it until then, and Back turned it off.
- **The toolbar** stayed open for 15 seconds under a resting finger and closed about ten seconds after it was lifted.
- **The pointer** had the same size in the whole picture and zoomed in on the touchpad. In **Touch** it is as small as in the picture and grew no further than that size.
- **Upright, lying and with letters half as large again**, the whole toolbar was on the screen and the help could be read.
- **The log of the PC** told four things apart: the phone left, somebody ended it at the PC, the network was gone, and the phone came back by itself.
- **The published files** have the right checksums and the same signature as before. The phone app of preview 8 was updated to this one and started.

Not tried yet: real fingers on a real phone, and the pointers of a real PC in this size.

### 25 December 2026, version 2.0.0-preview.8

Five repairs, tried with a simulated phone with Android 16 and a pretended PC.

- **Fingers.** In touchpad mode, a tap with two fingers on the picture is a right click. With the second finger on the round button, nothing of it gets to the PC, and the button still works.
- **Pointer.** The round button turned almost transparent while the pointer was under it. A mouse connected to the phone had its own arrow over the button and only the PC's pointer over the picture.
- **Cancel.** A removal that got no answer stopped. A test with the pretended Google proves that a stopped change never arrives there.
- **No internet.** The list said that the phone has no internet connection and called no PC offline.
- **Headphones.** Android has the app on its list for this signal, and tests prove what the app does then. The simulated phone has no headphones.

Not tried yet: unplugging real headphones, and a real Wi-Fi without internet.

### 25 December 2026, version 2.0.0-preview.7

New are OpenAI and Google as further AI services for the helper.

- **With a program that pretends to be these services** and objects to every mistake that their documentation names: mouse, keys, scrolling and text, Stop, a question before a risky step, wrong keys, no credit, refusals, a busy service, and one that no longer knows a part of the question. Nothing of a risky step happened before a clear yes. The old tests for Anthropic pass unchanged.
- **The settings** with all three services were seen in the PC app's window with a pretended engine.

Not tried yet: any of the three with a real key.

### 25 December 2026, version 2.0.0-preview.6

New are the optional part for programs that run as administrator and shorter times between updates.

- **On GitHub's machine**, with real administrator rights: turned on with the installed setup file, started by Windows and open after 0.08 seconds, moved the pointer, and gone after uninstalling NodeDesk, with its folder and its task.
- **The switch** and its question were seen in the PC app's window with a pretended engine, also without the approval of Windows.
- **Updates.** The owner's laptop had installed 2.0.0-preview.3 and preview.4 by itself, 20 seconds after each was ready. It found them late, because it looked only every six hours. Now it looks every 30 minutes.

- **In the real Task Manager** on a laptop with Windows 11: without the part its window did not move. With it, the mouse dragged the window by exactly 120 pixels and Alt+F4 closed it. The AI helper could not move it. This is a test now, `the_real_task_manager_can_be_used` in `crates/controls/tests/desktop`.
- **Found and repaired:** right after a click the window is not in front yet. NodeDesk chose the usual way again for that moment and tore the drag apart. Now everything that a person does takes the same way.

Not tried yet: the same from another device, and turning it on in the installed app.

### 24 December 2026, version 2.0.0-preview.5

Only the AI helper is new. It was tried with an AI service that only pretends to be one ([`service.rs`](../crates/helper/examples/service.rs)): it does what the person writes instead of thinking. So the way there and back is tried, and not how well an AI does its work.

- **Two copies of the PC app on one laptop**, one watching the other. The settings refused a wrong key and turned the helper on with another one. Then the helper worked on the real screen (2880 x 1800, shown at 175 percent) in a small test window: a click landed one dot beside its target, two lines with accents and an emoji were typed without a mistake, and shortcuts, a double click, scrolling and dragging the window worked. It paused when the watching copy clicked, went on after **Continue**, and typed nothing more after **Stop**. The log file had nothing private in it.
- **A simulated phone** with Android 16 and a PC with a pretended screen: writing an order with the phone's keyboard, the steps, a question with **Yes** and **No**, the small bar with **Stop**, pausing by a tap, **Continue**, and all of it upright and lying down. The button for speaking opened Android's own page for that. Nobody spoke to it.
- **Found and repaired:** a click in the very first moment after an order made the helper forget the order. There is a test for that now.

Not tried yet: a real AI service, which needs somebody's own key and costs a little, and anything of it between two real devices. The cost that NodeDesk shows is calculated from the prices of December 2026 and not compared with a bill.

### 24 December 2026, version 2.0.0-preview.4

After an hour of use between real devices, clicks did not arrive any more while the picture went on. The log file named no error. The cause was found by trying it: while a window of a program with more rights is in front, Windows throws away every click, key and movement that a program with fewer rights sends, on the whole screen, and reports success.

- **On the real desktop** of a laptop with Windows 11, a program with few rights stood for NodeDesk and an ordinary window for a program that runs as administrator. Without the change nothing arrived. With it, the first click arrived 0.1 to 0.3 seconds after the start, and typing worked too. This is a test now: `cargo test --test desktop -- --ignored` in `crates/controls`.
- **The sentences** for a click that does not arrive were seen in the PC app's window with a pretended engine.

Not tried yet: a real program that runs as administrator, such as the Task Manager, between two real devices. It is also not certain that this was the reason in that hour. The log file says so the next time it happens.

### 24 December 2026, version 2.0.0-preview.3

Only files are new, so only files were tried, without real devices: a simulated phone with Android 16, a PC with a pretended screen and the pretended Google, all on one laptop.

- **Phone to PC.** A file of 12 MB and a small one with an accent in its name were chosen on Android's page for files and sent together. Both were in the Downloads folder of the PC, with the same contents and the mark for files from another computer. The PC reported both in one notice.
- **PC to phone.** Three files were copied on the PC: 3 MB, a small one with accents and "&" in its name, and an empty one. The phone showed "3 files, 3 MB". Nothing was in its Downloads folder until **Save** was tapped. Then all three were there with the same contents. Saving one of them again made a second file and did not replace the first.
- **Cancel.** A file of 900 MB was cancelled on its way. Nothing of it stayed on the phone, and the file could be saved again.
- **The PC app's window** was tried in a browser with a pretended engine: the bar with **Save**, the progress in both directions and the sentences at the end.

Not tried yet: files between real devices, the window for choosing files and dropping files in the installed PC app, the Windows message about files that arrived, copying in the real Explorer, and Android 9 to 15.

### 24 December 2026, version 2.0.0-preview.2

**With real devices.** The owner signed in with a real Google account on two laptops and an Android phone. The devices found each other, and controlling a laptop from the phone and from the other laptop worked very well. The sound was good too. This was a first try of the basic things and not the list above. The networks were not written down.

**Before that.** NodeDesk was not registered with Google then. All of the following was done with a program that pretends to be Google ([`google.rs`](../crates/account/examples/google.rs)). The PC was a laptop with Windows 11, a closed lid, a 4K screen and many other programs running. The second PC was a second copy of NodeDesk on the same laptop. The phone was a simulated one with Android 16 in the same network, because no real phone had the app yet.

| Step | Two PCs | Phone |
| --- | --- | --- |
| 1. First connection | Each PC was in the list of the other within 2 s after signing in, and **Online** within 10 s. The picture came 1 to 3 s after the click | The PC was in the list and **Online** within 23 s after signing in, on a simulated phone that was very slow at that moment. The picture came 2 to 3 s after the tap |
| 2. Work | In a small test window, clicks landed one dot beside the target. Typing with accents and emoji, shortcuts, right-click, double-click, scrolling and dragging the window worked, and nothing stayed pressed at the end. A new picture came 75 ms after a turn of the wheel | With a pretended PC only: taps landed at most one dot beside the target. Two taps, press and hold, scrolling, dragging, enlarging, typing, Enter and Ctrl+A worked, and nothing stayed pressed |
| 3. Sound | Not tried, because both copies share the speaker | The phone played the sound of a pretended PC |
| 4. Text, without files | Not tried, because both copies share the clipboard | Text copied on a pretended PC was on the phone |
| 5. Another network | Only an interruption: NodeDesk was ended on the controlled PC. The other one said after 4 s that the connection was lost and tried again by itself. The picture was back 7 s after NodeDesk had been started again | Without a network the phone said so after 2 s. When the network was back, the picture was back within 5 s |
| 6. Closed lid | The lid was closed all the time, with a 4K monitor connected. Windows itself draws only about 30 pictures a second then | The same |
| 7. Lock | Only with a pretended PC | With the real lock screen: the phone said after 4 s that only someone at the PC can continue, and a tap changed nothing |
| 8. Restart | NodeDesk was ended and started again, and was signed in without a question. Windows was not restarted | After Android had ended the app it opened with the list, without signing in again |
| 9. Signing in | Worked again after signing out and after a removal. While Google did not answer, the PCs still connected, with the picture after 1 to 2 s. A PC with another account saw nothing and was refused | Now and then the simulated network cut off an answer, and the phone said that there was no internet. NodeDesk asks again since then |
| 10. Take access away | A removed PC said so after 20 s and could not come back without signing in. **End connection** worked at once, and signing out ended the connection too. Turning connections off was known on the other PC after 14 to 28 s | **End connection** on the PC ended it at once, and turned-off connections were named in the list and on the page within 2 s. A removal while connected was only tried between PCs |
| 11. Two PCs | This column | |
| 12. Update | An installed older copy found the new version, checked it, installed it and was online again 15 s after it had closed. A second try was ended in the middle of the installation, with 7 of 23 files. What Windows starts after the next sign-in repaired it within 20 s. The PC itself was not restarted | The new file replaces the old app. The app itself does not look for new versions. |

Not tried yet: the whole list above with real devices, mobile data, Android 9 to 15, Windows 10, several screens, a real restart, waking up from sleep, voice control with a real microphone, and a real connection with Windows Remote Desktop.

## Older versions

The test records of version 1 are in [its last state](https://github.com/berkkarabacak/nodedesk/blob/2af6e5df7e32504747779ff4e8913a4e0d8b09c4/docs/testing.md).

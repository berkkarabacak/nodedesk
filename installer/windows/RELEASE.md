NodeDesk 2 is one app on your PC and one app on your phone. Open both, sign in with the same Google account, connected. There is no code to type, no other program and nothing to set up on your router.

> Everybody with a Google account can sign in. Until Google has checked the name NodeDesk, its page for signing in may show `berkkarabacak.github.io` instead. If you signed in on a PC with 2.0.0-preview.2, sign out and in again there once. Otherwise Google ends that sign-in after seven days.

### Get started

1. **On the PC**, run `NodeDesk-Setup-x64.exe`, open NodeDesk and choose **Sign in with Google**.
2. **On the phone**, open `NodeDesk-Android.apk` to install NodeDesk, tap **Sign in with Google** and pick the same account.

Your PC is in the list on the phone. Tap it, and its screen appears. Do the same on every other PC: all your devices find each other by themselves.

You need Windows 10 (64-bit, version 2004) or later and Android 9 or later. The setup is not signed yet. If Windows warns, choose **More info → Run anyway**. Android asks once whether you allow the installation. `SHA256SUMS.txt` has the checksums of both files.

### New in 2.28.0

**A new start page on the PC.**

- **A card with a picture for each PC that is there.** Click anywhere on it to connect. The folder shows its files, and **...** has sending files, renaming and removing. You can still drop files on a card.
- **Everything else in one row.** PCs that are not there, and your phones, are behind **Other computers** or **Other devices**. Click the row to open it. You can still wake a sleeping PC from there.
- **Search** with the symbol at the top or the key **/**. It also finds what is behind the closed row.
- **The plus** says how you add another PC or phone. There is still no code.
- **New colours, letters and logo** in the whole PC app. The phone app looks as before.
- **The log says more** about the networks of both devices, to find out why a connection is slow.

### New in 2.27.0

**Steadier moving pictures, and a Wi-Fi that stays awake.**

- **Steadier moving pictures.** Windows makes 16 ms out of a very short wait unless a program asks for precise ones. NodeDesk does that now while somebody is connected. In pretended networks at home the slowest clicks were seen after 44 instead of 48 to 56 ms.
- **A Wi-Fi that stays awake.** To save power, the Wi-Fi of a laptop or a phone may sleep between two packets. While you control a PC, NodeDesk now asks Windows and Android to keep it awake. Both have a mode for that, and it ends with the connection. How much it brings depends on the Wi-Fi card, and it was not measured between two real devices yet.
- **The shape of your phone also after a screen saver.** If a screen saver went on behind the closed lid, the screen of the PC could keep its usual shape.
- **The log says more:** the shortest and the longest way there and back.
- **Update both devices.** Each one only looks after its own Wi-Fi.

### New in 2.26.0

**The screen of the PC takes the exact shape of your phone.**

- **No black bars, and larger text.** With the lid closed and no monitor, the screen of the PC only exists for NodeDesk. Now it gets the shape of your phone to the dot, upright, on its side or unfolded, with text at 150 %. The picture is sent as it is, so letters stay sharp.
- **You do nothing for it.** It happens by itself when you connect with the phone, and it follows when you turn or unfold it. When you leave, the PC has its usual size again.
- **A real screen is never changed by itself.** If you want that as well, choose **Settings → Picture → Fit to this phone → Always**. There it still takes the nearest size that the monitor knows.
- **PC and phone both need this version.** On the PC it belongs to **Settings → Reach this PC when it is locked**, which is on by itself.

### New in 2.25.0

**A fast picture with the lid closed.**

- **60 pictures a second instead of 13.** When no screen of a PC is lit, Windows hardly draws any more, and no program can show more than Windows draws. NodeDesk now gives Windows a screen that is not really there. Measured on a real laptop with the lid closed.
- **You do nothing for it.** The screen comes when a device connects, and that takes less than a second. It goes when you open the lid or turn a monitor on.
- **It belongs to the part for the lock screen** (**Settings → Reach this PC when it is locked**), which is on by itself. On a laptop where Windows asks before it changes something, NodeDesk asks once for the new part, when its window is open there.
- **NodeDesk brings the small driver itself.** It is made for this only, runs outside the core of Windows, and is signed on your PC with a key that is never written down. Turning the part off or uninstalling NodeDesk removes it. [How it works](https://github.com/berkkarabacak/nodedesk/blob/main/docs/virtual-screen.md)

### New in 2.24.0

**Files travel much faster over a Wi-Fi that is not perfect.**

- **A lost packet no longer slows a file down.** Every Wi-Fi loses a few now and then. Until now each of them was a reason to brake, so a file could fall to a tenth of what the network can carry. In pretended networks it went up from 4 to 58 MB a second where 1 in 100 packets gets lost, and from 8 to 79 on a restless Wi-Fi.
- **Over a cable or a calm Wi-Fi it is as fast as before.** There NodeDesk already used more than 90 % of the network.
- **The sending device needs this version.** The other one only needs any version since 2.0.0-preview.16.
- **The log says what a large transfer was like:** how many packets got lost and how long they took. No names and no addresses.
- Between two real laptops over the Wi-Fi at home, a file of 400 MB went at 62 to 69 MB a second, after 26 to 37 with the version before.

### New in 2.23.0

**Use your PC from a browser, on a computer without NodeDesk.**

- **Open [the page](https://berkkarabacak.github.io/nodedesk/control/), sign in with the same Google account and choose a PC.** You see its screen, hear its sound and use the mouse, the keyboard and copied text. Nothing is installed on that computer.
- **It is off until you turn it on** at each PC: **Settings → This PC → Allow control from a browser**.
- **It ends by itself** when you close the page, and after an hour at most. A browser gets no files and no microphone, and the lock screen and programs that run as administrator stay out of reach.
- **Use it only on computers that you trust.** Whoever controls that computer can see your screen and what you type. Read [what it means](https://github.com/berkkarabacak/nodedesk/blob/main/docs/security.md#control-from-a-browser).
- This is new and was tried only on one laptop so far. Sound and copied text in the browser have not been tried yet.
- **The picture leaves the PC a few thousandths of a second sooner.**

### New in 2.22.0

**Reach a PC that is locked, or that has just started again.**

- **The lock screen.** You see it on your other devices, and you unlock the PC with its PIN or password, as if you sat in front of it. NodeDesk never saves them. If Windows waits for your face, NodeDesk picks the PIN or the password for you.
- **After a restart** you can sign in to Windows from another device. Before, somebody had to do that at the PC first. This has not been tried on a real PC yet.
- **The permission questions of Windows** can be seen and answered from another device too, if programs that run as administrator are on.
- **It is on by itself.** Windows has to approve it once on each PC: open NodeDesk there and choose **Yes**. Where Windows is set up to approve without a question, you have nothing to do.
- **What that costs:** NodeDesk adds a small service to Windows. Whoever gets into your Google account, or holds your unlocked phone, can then try to sign in to this PC, but needs its PIN or password. You can turn it off under **Settings → This PC**. Read [what it means](https://github.com/berkkarabacak/nodedesk/blob/main/docs/security.md#the-lock-screen).

### New in 2.21.0

**Open a PC and use it, as if you sat in front of it.**

- **Your microphone is on by itself.** When you open a PC from a PC, programs there hear you at once. Before, you had to turn it on each time. If you turn it off for one PC under **Sound**, it stays off there. To turn it off everywhere, open **Settings → Using another PC**.
- **Programs that run as administrator work too**, for example the Task Manager or a terminal with all rights. Windows has to approve that once on each PC: open NodeDesk there and choose **Yes**. Where Windows is set up to approve without a question, you have nothing to do.
- **What that costs:** while a device is connected, a harmful program that already runs on that PC could misuse this to get more rights. You can turn it off under **Settings → This PC**. Read [what it means](https://github.com/berkkarabacak/nodedesk/blob/main/docs/security.md#programs-that-run-as-administrator).

### New in 2.20.0

**Your devices find the direct way again, so the picture is quicker.**

- **No more slow connection for no reason.** Two devices talk directly if they can, and only otherwise through a server. For that, each has to know how the internet sees it. Since 2.3.0 NodeDesk could forget this after a few seconds, and then the direct way was found only sometimes, even at home. Now it remembers it, and asks again within seconds when it is needed.
- **Files: how much and how long.** In **Both folders side by side**, NodeDesk says how much you have marked and about how long it will take, and when a cable would be faster.

Install it on both devices to get the whole effect: the PC that you control and the device in your hand.

### New in 2.19.0

**Each PC can have a window of its own, and you choose how to get from one PC to another.**

- **Windows of their own** (PC). Pull a tab out of the row, or right-click it and choose **Open in its own window**. Each PC then has its own place in the taskbar and in Alt + Tab, and you can see two PCs side by side. Nothing is connected anew. One click makes it a tab again.
- **Always like that, if you prefer:** turn on **Open each PC in its own window** in the settings. NodeDesk remembers where each window was.
- **Shortcuts on the PC.** Ctrl + Alt + 1 to 9 go straight to a certain PC, and Ctrl + Alt + Page Up and Page Down to the next open one. You can change or remove each of them in the settings under **Shortcuts**.
- **Shortcuts on the phone.** A new page in the settings: choose a gesture that brings you to a certain PC, to the next one or to the cards of all open PCs. A PC can also have a button beside the round button. What gestures do and your own shortcuts are on this page now, too.

Your mouse, keyboard, clipboard and microphone always belong to the one PC that you are using at the moment. Only NodeDesk on the device in your hand has to be new.

### New in 2.18.0

**The screen of your PC fits your phone.**

- **Fit to this phone** (phone, in the menu while you see a PC, and in the settings under **Picture**). The screen of the PC takes the shape that suits your phone best, upright or on its side, and text there gets large enough to read. Turn the phone, fold or unfold it, and the PC follows after a second.
- **By hand, if you like:** choose the size of the screen and the size of the text in the same place, each by itself.
- **Everything goes back** when you turn it off, and one minute after the connection has ended: size, text and the places of the windows. This also works if NodeDesk or the PC stops in the middle.
- **It stays on** for your next connections until you turn it off. Each phone decides for itself.

It is off at first, because the screen at the PC changes too, and open windows move. Nothing has to be installed. The PC can only use sizes that its monitor knows, so narrow black edges can remain. Both devices need 2.18.0. The part for Windows was tried on a real PC, the part for the phone on simulated phones only.

### New in 2.17.0

**Your PC learns to hear you with one tap, and a foldable phone becomes a small laptop.**

- **Set it up** (phone). If a PC cannot hear your phone yet, the phone says so once and has the button right there. The menu has it too, under **Microphone**. Then the sound check opens by itself and shows whether your voice arrives. Windows asks for one approval at the PC.
- **The same on the PC.** The first page of NodeDesk offers it in one line that you can close.
- **Half open, like a small laptop** (foldable phones). Put the phone on the table with the fold lying across: the picture of the PC is above the fold, a keyboard and a touchpad are below it. In **Touch** you can still tap the picture itself. Hide the keyboard, and the touchpad gets all the room.
- **The menu on wide and on low screens:** **End connection** always stays in sight, and an unfolded phone uses its width.

The button works with every PC that has 2.12.0 or newer. All of it was tried on simulated phones, not yet on a real foldable phone.

### New in 2.16.0

**Your settings follow you.** Change something on one device, and your other devices have it too. A new phone or PC takes over your settings as soon as you sign in.

- **What goes along:** your own shortcuts and gestures, the quality of the picture, the look, the keyboard, the pointer and the buttons of the toolbar. Phones share with phones, and PCs with PCs.
- **Your shortcuts also on the PC.** What you made on the phone is in the menu **More** when you control one PC from another.
- **What stays on each device:** whether others may connect, administrator rights, the lock, the clipboard, microphone and sound.
- **Where it is:** in the hidden folder of your own Google account that already holds the list of your devices. There is no server of NodeDesk, and nothing new to allow. Pictures of the screen, files, typed text and keys of AI services are never in it.
- **Turning it off:** **Same settings on all devices**, in **Account**, on each device by itself.

All devices need 2.16.0 for this. It was tried with automatic tests and a program that pretends to be Google, not yet with real devices.

### New in 2.15.0

Four small things that make every day easier.

- **Less data on mobile networks** (phone). Turn on **Save data on mobile networks** in **Settings → Picture**. The picture is then less sharp there by itself, and as sharp as before in Wi-Fi.
- **A light look** (phone). Choose dark, light or like the phone in **Settings → This phone**. It stays dark until you change it.
- **A report if something does not work** (phone and PC). In **About NodeDesk**, one button makes a file with what NodeDesk did last. It has no names, no addresses and nothing that you typed. The phone asks where it should go, the PC saves it beside your received files. Nothing is sent by itself.
- **A shorter way to send a file back** (PC). While one of your devices is connected to a PC, its name stands directly in the right-click menu of files there. Before, it was only in a second menu.

This was tried with automatic tests and on a simulated phone, not yet with real devices.

### New in 2.14.0

**The phone app has a new, much simpler look.** Everything is smaller and calmer, and the content has the room.

- **Your PCs are one short list.** All rows have the same size. A dot shows whether a PC is there, and **Connect** is right beside it. The big title and the big card are gone. Renaming, removing and sending files are in the menu of each PC.
- **The settings are a short menu** instead of one endless page: account, touch, keyboard, toolbar, picture, sound, this phone. Everything that you have chosen stays as it is.
- **No more big message that NodeDesk is up to date.** You only see a small dot when there is something new.

Nothing has changed on the PC. This was tried on a simulated phone: upright, on its side and with very large letters.

### New in 2.13.0

**Get a file from the other PC with one click.** You see the screen of another PC and want a file from there? Click the file, then press the new button **Get files** in the bar at the top. It lands in the Downloads folder of the PC in front of you.

- **Several files and whole folders** work too, from a folder window or from the desktop.
- **No menu and no copying.** The right-click menu, and copying there and pasting here, still work as before.
- **It tells you what is wrong** if nothing is marked.

Both PCs need 2.13.0. PCs with 2.1.1 or newer update themselves. Nothing has changed on the phone. This was tried with automatic tests and a real folder window of Windows 11, not yet between two real PCs.

### New in 2.12.0

**Every PC can hear your phone now.** Programs on a PC only hear a phone through a virtual microphone, and until now you had to have one already. NodeDesk brings one along and sets it up with one button: in **Settings → This PC**, or from the phone in **Sound check**.

- **Windows asks once** whether you allow it, and somebody has to choose **Yes** at that PC. Some PCs need a restart after that.
- Nothing is installed as long as nobody presses the button. If the PC has a virtual microphone already, NodeDesk uses that one.
- It is VB-CABLE by VB-Audio, a donationware. All participations are welcome: [www.vb-cable.com](https://www.vb-cable.com). It is free for private use. At work you need a licence of its maker. <!-- names-ok: its licence asks for it -->
- It has its own entry in the list of apps in Windows, and stays there if you remove NodeDesk.

**Speak to type is better, and you choose who listens.** In the settings of the phone, under **Speak to type**:

- **NodeDesk on the PC** turns your words into text, on the PC itself and without the internet. In our test with recorded computer voices it got half as many words wrong as the speech service of the phone. It knows English, Spanish, Italian and Portuguese. If you speak another language, or the PC cannot do it, your phone helps out by itself.
- **This phone** uses its own speech service, as before.

The new version begins with **NodeDesk on the PC**. The PC and the phone both need 2.12.0. The setup file is larger, because it contains what turns speech into text.

This was tried with a simulated phone and computer voices, not yet with a real voice. The new microphone could not be set up for a test yet, because the laptop that we use has one already.

### New in 2.11.0

**Speak to type stays on until you turn it off.** Tap it, talk as long as you like, and tap it again. Until now the phone stopped listening after each short pause and began again, often with a beep, and a sentence could get lost.

- **Long pauses do not matter.** NodeDesk keeps listening itself and types one sentence after the other. This needs Android 13 or newer. On older phones it works as before.
- **You see your voice.** The bar shows it as a moving wave, with a large button to stop. The button for it has a new picture.
- **It turns itself off** only when nobody has spoken for 10 minutes, or when you leave the page.

**A new first page on the phone.** It shows your PCs and nothing else. The one you used last is large, the others are small cards beside each other. A new version is only a small dot at the settings. The list of sent files opens with a button at the top, and your other phones are in the settings.

**A clearer sound check on the phone.** You see two waves for your voice, one from the phone and one from the PC, and one clear answer: the PC hears you, or what to do.

Only the phone app has changed. This was tried on a simulated phone with a computer voice and the speech service of Android, not yet with a real voice on a real phone.

### New in 2.10.0

**The folders of both PCs beside each other.** Press the button with the folder on the card of a PC. This PC is on the left, the other one on the right. Choose files or whole folders on either side and copy them to the other. You do not have to open the screen of the other PC.

- **Nothing can get lost.** You can only copy there. Nothing can be deleted, renamed or opened, and a file that exists is never replaced.
- **Copies land in the Downloads folder** of the PC that gets them, as always.
- **They go on after a break,** and everything is checked at the end.
- **It is as safe as the rest.** Only your own devices see the folders. A locked PC shows nothing, and **Allow connections to this PC** turns it off. A phone never shows its folders.

Both PCs need 2.10.0. PCs with 2.1.1 or newer update themselves.

### New in 2.9.0

**Two devices in the same network, and still slow?** Then they found no direct way to each other, and everything went through a server on the internet. This version looks harder for the direct way and tells you what it found.

- **It keeps looking for the direct way,** every 10 seconds in place of once a minute.
- **You can see how you are connected.** On a PC, press the three dots over the picture. On the phone, open the menu of the toolbar. The last line says whether the connection is direct.
- **It tells you a likely reason.** A VPN on one of the two PCs, often one of a company, can shut out the network at home. If NodeDesk sees one, it says on which device.
- **The picture changes its size less often** when the connection is sometimes slow and sometimes quick.

Update both devices, because each one tells the other what it knows. This was tried with automatic tests, not yet between two real PCs.

### New in 2.8.0

**Quicker and steadier on a bad network.** On bad Wi-Fi, on mobile data and over long ways, some of the data gets lost. Until now each loss held up the picture, and NodeDesk took it for a full line and slowed down.

- **Lost data is repaired at once.** A little extra data goes along when something gets lost, and the other device puts the missing part together itself. It does not have to ask for it again.
- **It does not slow down any more only because something got lost.** The picture stays sharp and keeps moving.
- **Clicks and keys go twice,** so a lost one is not late.
- **After a short break it goes on sooner.**

| Made-up bad network, a film on the screen | 2.7.0 | 2.8.0 |
|---|---|---|
| 1 of 100 packets lost: data for the picture | 4.8 Mbit/s | 16.0 Mbit/s |
| 5 of 100 packets lost: data for the picture | 1.6 Mbit/s | 16.0 Mbit/s |
| Mobile data, 2 of 100 lost: pauses in 20 seconds | 13 | none |
| Far away, 1 of 100 lost: pictures each second | 24 | 50 |

Both devices need 2.8.0 for the repairs. This was measured on one PC with made-up networks, not yet between real devices. If two of your devices in the same Wi-Fi do not find the direct way to each other, they are still slower than they should be. That comes next.

### New in 2.7.0

**A slimmer bar at the top of the Windows app.**

- **A plus beside the tabs.** It shows your other PCs that are online. One click opens one in a new tab.
- **A small house** takes you back to your list of devices.
- **Only symbols.** Rest the mouse on one to see its name.
- **One button for all sound:** speakers, microphone, test sound and **Silent there**. While your microphone is on, a small coloured microphone is on that button.
- **AI helper** is behind the three dots now.

**A livelier clipboard.** Press the clipboard symbol to see what you can paste now.

- Copied pictures are shown larger, with their size.
- Copied files are in a list with their sizes. Photos, films and PDF files that you copied on this PC have a small preview.
- It says where something was copied and when. A dot on the symbol lights up when something new is there.

Nothing has changed in the phone app. It gets the same number so that both fit together.

### New in 2.6.0

**Switch between your PCs on the phone.** Up to four PCs stay open, and you go from one to another without connecting again.

- Tap the button with the name of the PC. A card for every open PC appears, with a small picture of what you saw there last. Tap a card to go there, or tap the cross to end that connection.
- Swipe sideways on that button for the next PC.
- Going back to your list ends nothing any more. PCs that are open have a sign there. To end a connection, choose **End connection** in the toolbar, in the menu of the PC in the list, or the cross on its card.
- Only the PC that you see gets what you type, say and copy. The others send no picture and no sound until you come back, and your files go on.
- When you leave the app, only the PC that you saw last stays connected for up to ten minutes. The others connect again when you go there.

**Corrected:** pictures that somebody copied on the PC did not reach the phone any more. They do again.

Nothing has changed in the Windows app. It gets the same number so that both fit together.

### New in 2.5.0

**Files go from your PC to your phone.**

1. On the PC, press **Send files** on the card of your phone, or drop files or a whole folder on its name. A right-click on a file in Windows works too.
2. Open NodeDesk on the phone. The files arrive in its Downloads folder.

- If NodeDesk is not open on the phone, the files wait for up to 7 days. A phone sleeps while nobody uses it, so nobody can wake it from outside.
- The phone needs Android 11 or later, and both devices need version 2.5.0.

**Share photos straight from the gallery.** Tap **Share** in the gallery or another app, choose **NodeDesk**, and tap the PC. You do not have to open NodeDesk first.

**You can leave the phone app while files move.** They go on in the background, and a message tells you when they are there. Android asks once whether NodeDesk may show messages. If a PC is not there, the phone waits 3 minutes for it. After that it goes on when you open NodeDesk again.

### New in 2.4.0

**Speak, and the PC types it.** This works with every PC that has NodeDesk, and nothing else is needed there.

1. On the phone, open your PC and tap where the text should go.
2. Tap the new button **Speak to type** and talk.
3. Your words appear on the PC, sentence after sentence. **Enter** presses Enter, and **Stop** ends it.

- Your phone turns your voice into text, usually with the speech service of Google. For that, most phones need the internet. NodeDesk gets only the text and keeps nothing.
- If your phone has several languages, one tap in the bar changes the language that you speak.
- The button is beside the round button and in the bar. There are up to four such shortcuts now, so your own ones still fit. You choose them in the settings under **Toolbar and shortcuts**.
- It stops by itself after 2 minutes without a word, and when you leave the PC.

**Sound check on the phone.** It is in the menu of the round button. Bars show how loud your voice is on the phone and how loud it arrives on the PC, and the same for the sound of the PC. If something is missing, it says so in plain words.

**Programs with a microphone of their own hear you too.** If the PC has a virtual microphone, your phone becomes the usual microphone there. A program that was set to another one did not hear you until now. That other microphone is off while the PC hears your phone, and comes back afterwards. It stays on if a program needs it to pass on its sound into the virtual microphone.

While Windows is locked, a PC may pass on no sound at all. So unlock it before you speak to its programs.

**The phone app is new again.** It has everything of versions 2.1 to 2.4: the see-through keyboard, copied pictures, a black screen on the PC, waking a sleeping PC, its own lock, and the nearer way between your devices.

### New in 2.3.0

**Controlling another PC is faster.** There is nothing to set up. Install it on both PCs for the full effect.

- **Shorter way between the PCs.** Often two PCs cannot reach each other directly, and a public server in between passes the encrypted data on. NodeDesk now measures which of these servers is the nearest and stays with it. Before, a PC in Europe could end up with one in America, and every click went there and back.
- **Pictures reach the window in half the time**, about 9 instead of 20 thousandths of a second on our test PC. Clicks and keys leave it sooner too, and one no longer waits for the one before.
- **Up to 120 pictures per second** instead of 60, if your screen, the other screen and the connection are quick enough. On a slower connection it stays as it was, because more pictures would only be blurrier. This is for the automatic picture, from PC to PC.

### New in 2.2.0

The first two are in the bar over the picture of another PC. In a narrow window they are under **More**.

- **Sound check before a meeting.** Press **Sound**. You see which speakers and which microphone each of the two PCs uses, each with a bar that shows how loud it is now. Choose another one there, also on the other PC.
  - **You hear the other PC:** press **Play a test sound**. It plays over there, both speaker bars move, and you hear it here.
  - **The other PC hears you:** turn on **Use my microphone on** and speak. Both microphone bars move. While your microphone is on, a button in the bar says so and turns it off.
  - The other PC needs version 2.2.0 to show its devices. For your microphone it also needs a virtual microphone, as with the phone. If it has none, NodeDesk says so.
- **See the shared clipboard.** Press **Clipboard** to see what you can paste now, and on which PC it was copied: text, a picture or files. The switch there turns sharing off. What a password manager copies is never shown.
- **Minimize hides NodeDesk completely.** It leaves the taskbar, and only its icon next to the clock stays. Click the icon to get the window back as it was. Connections to other PCs stay open. If you do not see the icon, it is behind the small arrow there, and you can drag it out.

### New in 2.1.2

- **New button: Check for updates.** It is in the settings under **About NodeDesk**. If there is a newer version, NodeDesk loads it, and **Update now** installs it. You can still do nothing: NodeDesk updates itself when nobody uses it.
- **The choice of the picture (Automatic, Less data, Sharpest) is only in the settings now**, under **Using another PC**. It counts for all your PCs, also for one that is open. It no longer takes up room on the screen of the other PC.

### New in version 2.1

| New | What it does | Where |
| --- | --- | --- |
| **Copy and paste files** | Ctrl+C on one PC, Ctrl+V in a folder of the other one | PC to PC |
| **Send with a right-click** | Right-click files or folders in Windows and choose your other PC | PC to PC |
| **Wake a sleeping PC** | Open it as usual. NodeDesk wakes it by itself if it can | Phone and PC |
| **Black screen there** | Nobody near the PC sees what you do | Phone and PC |
| **See-through keyboard** | It lies on the picture, and the picture stays as large as it is | Phone |
| **Several devices on one PC** | Up to eight at the same time. Nobody is thrown out | Phone and PC |
| **Copied pictures** | Copy a screenshot here, paste it there | Phone and PC |
| **Very large files** | Pause, go on, and everything is read again at the end | PC to PC |

**Copy and paste files.** While you control a PC from another one, copy files or folders on either of them and paste them into a folder of the other. Windows shows its usual window for copying. Up to 2,000 files and folders at a time. For more, use **Send files**.

**Send with a right-click.** You do not have to open NodeDesk. Windows 11 shows the entry under **Show more options**. If the other PC is off, the files wait for it. **Settings → Files** turns the entry off.

**Wake a sleeping PC.** Your device and your other PCs call it. This works after you were connected to it once with this version, if one of your devices is in the same network and if the PC allows it. A PC that was shut down stays off, and some laptops do not listen in Wi-Fi.

**Black screen there** is in the toolbar of the phone, and on a PC under **More**. Any key pressed at the PC shows its screen again, and it is back when you leave. The other PC needs this version for it.

**See-through keyboard.** On the phone, choose it in the settings under **Which keyboard**. You decide how much you see through it, and between QWERTY, QWERTZ, AZERTY and Turkish Q.

### Also new since 2.0.0-preview.14: copied pictures, and more under More

- **Fixed: a copied text did not arrive on the other PC.** That happened if you copied it before you connected, or in the seconds before a connection broke. Now Ctrl+V on the other PC pastes it. Only the PC that you sit at needs this version for that.
- **Copy a picture on one device and paste it on the other**, for example a screenshot. Until now only text did that. Between two PCs it works by itself. On the phone, tap **Paste** to send a picture to the PC. What you copy on the PC can be pasted in the apps of the phone.
- **You can turn sharing off.** **Share the clipboard** in the settings is a switch for each device. When it is off, nothing that is copied leaves that device or reaches it.
- What a password manager copies always stays where it is, as before.
- A picture can have up to 24 MB. The phone makes very large photos smaller. To send one in full size, send it as a file.

Both devices need version 2.1 for pictures and files. Text works with older ones, too.

**In the window of another PC**, the button **More** now has:

- **Size:** the whole picture, or its original size up to 200 %. If it is larger than the window, move the pointer to an edge to see the rest.
- **Keys** that your own Windows would take, such as the Start menu and the last window.
- **Save a picture** of what you see, in the folder for your files.
- **Silent there:** the loudspeakers of the other PC are off while you are connected, and you still hear its sound. On the phone, this is **Keep the PC silent** in the settings. The other PC needs version 2.1 for it.

**Past connections** in the settings shows which of your devices used this PC, when and for how long. The list never leaves the PC, you can clear it, and signing out deletes it.

**Unlock before connecting**, in the settings of the phone: it asks for your finger, your face or your PIN each time you open a PC. It is off at first.

A sign tells you when the connection is slow, and all pages can be used with the keyboard alone.

### Also new since 2.0.0-preview.14: very large files, safely

For example a backup of hundreds of GB from one laptop to another.

- **Everything is read again at the end.** When all files have arrived, the other PC reads each one once more from its disk and compares it with the original. The list then says **checked**. You can use the files already while this goes on.
- **Pause and Go on.** Stop a large batch whenever you need the network, and let it go on later where it was. It also stays paused when you restart the PC.
- **No slow detour by itself.** If your devices find no direct way to each other, more than 10 GB wait for one. **Send anyway** sends them at once.
- **A break costs almost nothing**, as before: after a lost connection or a restart, files go on where they stopped.
- In a trial between two copies of NodeDesk on one laptop, 11 GB were there after 68 seconds and read again 8 seconds later. Between two laptops, the Wi-Fi or the cable sets the speed.

Both devices need version 2.1 for the second reading. Pause and the direct way need it only on the device that sends.

**Signing out without internet:** the device used to stay in the list of your other devices until you removed it there. Now it says so and leaves the list by itself as soon as there is internet again. Until then it lets nobody in.

### Also new since 2.0.0-preview.14: several devices on one PC at the same time

- **Nobody is thrown out any more.** Your phone, your laptop and up to six more of your devices can use the same PC together. Before, the newest one took the place of the one before.
- **Each device has its own picture**, with its own quality and sound, and can look at another screen of that PC. All of them move the same pointer, so take turns.
- **The PC shows who is there**, at the lower edge of its window. **Disconnect** sends one device away, or all.
- **One microphone at a time.** Programs hear the device that turned its microphone on last.

Only the PC that is used needs version 2.1. Your other devices can stay as they are.

**On the phone:** since 2.0.0-preview.13, NodeDesk there tells you about a new version, and you tap **Update**. If yours is older, open the new file there once and install it over the old app. You stay signed in.

### New in 2.0.0-preview.14: several PCs in one window, and faster files

**Tabs in the Windows app**

- **Open as many PCs as you like.** Each one gets a tab with its name, next to the start page. One click changes from one to the other, without connecting again.
- **Only the PC in front sends its picture and sound.** The others stay connected and wait, so the one that you use stays fast. Mouse, keyboard and the shared clipboard belong to the PC in front, too.
- **A tab shows when its connection is lost**, and goes on by itself. The other tabs do not notice.
- **With the keyboard:** Ctrl + Alt + Page Up and Page Down change the tab, also in full screen.

Only the PC that you sit at needs that version.

**Large files go almost three times as fast**

- While nobody looks at a screen, files may use the whole network. Between two copies of NodeDesk on one laptop, 1 GB went at about 175 MB a second. Before, it was 60. A normal Wi-Fi is slower than that.
- As soon as somebody opens a screen, the files step back, so that the picture stays smooth.
- Both devices need that version for it.

### New in 2.0.0-preview.13: the phone tells you about new versions


- **NodeDesk on the phone says when there is a new version**, below the list of your PCs. Tap **Update**, and it loads and installs itself. Android asks once whether NodeDesk may do that.
- **Nothing is loaded before you say so.** You see how large it is, and whether your network may cost money.
- **It never gets in your way.** Loading stops while you use a PC, and goes on afterwards where it was. **Later** puts the message away for three days.
- **Each file is checked.** The phone takes only a file that was signed by NodeDesk. Android checks it once more.
- **Google may recommend a scan** of a version that it does not know yet. It gets a copy of NodeDesk then, and nothing of yours. If you do not want that, choose **More details → Install without scanning**.
- **Settings → New versions** shows which version you have. You can look at any time, or turn off looking.

**If the versions on phone and PC do not fit together,** the phone now says which one of the two is old.

### New in 2.0.0-preview.12: easy files, and a new Windows app

**Send files without opening the other PC's screen**

- **Drop files or whole folders on the name of a PC** in NodeDesk, or press **Send files**. From the phone, tap **Send files** on a PC or in its menu.
- **They go on after a break.** If the internet stops for a moment, the files continue where they were. Also if a PC restarts in the middle. If the other PC is off, they wait and go out when it is there again.
- **You see what happens:** how much is done, how long it takes, and a list of what was sent and received.
- **Each file is checked at the end.** Only a file that arrived whole gets its name. A file that is already there is never replaced.
- Received files are in **Downloads**, or in another folder that you choose in the settings.

This needs the new version on both sides. With an older one, files go the way they did before.

**A new Windows app**

- **A new look** for every page, also for small windows and large letters.
- **New settings:** the folder and the message for received files, picture, sound, the Windows key, and fingers on a touch screen.
- **NodeDesk remembers picture and sound** for each PC.
- **On a touch screen**, hold for a right-click and scroll with two fingers. In the settings, your fingers can also work like on a touchpad.

**On the phone:** a tap counts from the first moment. Before, NodeDesk missed a tap in the first half second after it opened.

**Safer:** if you turn off connections to a PC, they stay off in one more rare case, in which another program holds the settings of NodeDesk for a moment.

### New in 2.0.0-preview.11: faster, and made for the phone

**Faster**

- **Taps show much sooner.** On some phones the result of a tap could stay hidden for about two seconds. In our tests it now shows in about a tenth of a second at home.
- **Your PCs are in the list at once** when you open the app. NodeDesk checks in the background which of them are online.
- **The picture of the PC opens faster**, and only once.

**Easier to use on the phone**

- **A new look**, and a **settings page** with many choices.
- **The phone starts as a touchpad.** You can change that to **Touch** in the toolbar or in the settings. If you changed it before, your choice stays.
- **The keyboard opens by itself** when you tap a text field on the PC. One touch closes it and opens it again. With some programs it cannot tell that there is a text field.
- **Zoom goes to the place where your fingers are.**
- **Buttons beside the round button**, at first keyboard and microphone. You choose up to three.
- **In Touch, press and hold before you drag.** A tap and a drag right after it no longer does this.

**Your own shortcuts and gestures**

- **My shortcuts:** make a list of your own, for example "Tidy up" = Ctrl + Alt + F13, and put each one on a gesture or on a button. The keys F13 to F24 are there too. No keyboard has them, so they are free for your own scripts on the PC.
- **Three fingers to the left or right** change the desktop of Windows. Three fingers up show all windows.
- **Two fingers to the left or right** scroll sideways, or do what you choose.

**The microphone is on by itself**

- When you connect to a PC with a virtual microphone, programs there can hear your phone. The first time, NodeDesk asks you, unless you already allowed the microphone in 2.0.0-preview.10. A small green dot shows that it is on, and a touch on it lets you turn it off.
- If you turn it off, it stays off until you turn it on again. In the settings you can choose that it is only on when you want it, or only while you hold the button.
- It goes off when you leave the app. NodeDesk records nothing.

**On the PC:** the button **Send files** now has its name on it in every window size.

Install it on the phone and let your PCs update themselves. The faster taps need the new version on both.

### New in 2.0.0-preview.10: your phone is the microphone

Programs on your PC can hear your phone, for example **Skydive** in the ChatGPT app. You speak to your phone, and the PC listens.

- **It only works if the PC has a virtual microphone.** Some sound programs bring one. NodeDesk does not bring its own yet.
- **A program that goes on listening hears the PC's own microphone** as soon as yours is off. So stop listening in that program first.

### New in 2.0.0-preview.9: easier to touch

- **The right-click menu opens reliably.** Press and hold, or tap with two fingers. Both work in **Touch** and in **Touchpad** now, also if your fingers slip a little. The menu opens when you lift your finger.
- **Press and hold, then drag** moves a window or selects text in **Touch**. A tap and a drag right after it still does the same.
- **Right-click is also a button** in the toolbar. After it, your next tap is a right-click.
- **The mouse pointer is no longer too large.** It keeps about the same size, whatever its shape and however far you zoom in.
- **The toolbar stays open while you use it.** Before, it closed after ten seconds even then.
- **Help for both ways to use your fingers.** The first time you use **Touch** or **Touchpad**, the phone shows what your fingers do there. The question mark in the toolbar shows it again.

All of this is on the phone. The log of the PC now says why a connection ended.

### New in 2.0.0-preview.8: five repairs

- **Unplugged headphones.** The sound of your PC no longer goes on through the loudspeaker of the phone. It turns off, and you can turn it on again in the toolbar.
- **A second finger on the toolbar** of the phone no longer clicks on the PC.
- **The mouse pointer stays visible.** The round button on the phone turns almost transparent while the pointer is under it. With a mouse connected to the phone, its arrow no longer disappears over the buttons.
- **Cancel really cancels.** If renaming or removing a device takes long and you cancel, it stops. If Google already has the change, your list shows that soon.
- **No internet is called no internet.** On a Wi-Fi without internet, the phone says so instead of showing your PCs as offline.

All five are about the phone. Cancel is repaired on the PC, too.

### New in 2.0.0-preview.7: more AI services for the helper

The AI helper works with **Claude** by Anthropic, **GPT** by OpenAI and **Gemini** by Google. Choose one on the PC that you control, under **Settings → AI helper**, and paste your own key from there. Each service gets a key of its own, so you can change between them.

- **OpenAI and Google can want your yes** before a step that they find risky. The helper then shows you what it wants to do and waits. Nothing happens until you press **Yes**.
- **With Google, use a key from a project with billing.** Without billing, people at Google may read what the helper sees.
- These two were only tried with a program that pretends to be the service. Begin with something harmless.

Only the PC that you control needs 2.0.0-preview.7. Your phone and your other devices can stay as they are.

### Programs that run as administrator

You can click and type in programs such as the Task Manager, if you turn it on.

1. **On the PC that you control**, go to **Settings → Control programs that run as administrator** in NodeDesk. Read the question and choose **Turn on**. Windows asks for your approval.
2. **Connect again.** Clicks and keys now arrive in such windows too.

Please know this before you turn it on:

- It is off by default. A small part of NodeDesk then runs as administrator while a device is connected.
- Other programs in your Windows account could misuse that part to get the same rights. So turn it on only if you need it. [What you give up](https://github.com/berkkarabacak/nodedesk/blob/v2.12.0/docs/security.md#programs-that-run-as-administrator)
- The AI helper does not get these rights. The lock screen and permission questions of Windows stay out of reach.
- It needs a Windows account that is an administrator itself. Turning it off removes the part again, and so does uninstalling NodeDesk.

Only the PC that you control needs 2.0.0-preview.6 or later. Update your other devices too, so that they tell you about the switch.

**Your PCs also get new versions sooner.** From this version on, NodeDesk on the PC looks for updates every 30 minutes instead of every six hours, and installs them when nobody is using it. So all your PCs soon have the same version. The step to this version can still take a few hours.

### New in 2.0.0-preview.5: an AI helper

Say what you want done on your PC, for example "Open the newest file in Downloads", and watch an AI do it with the mouse and the keyboard. It is off until you turn it on.

1. **On the PC that you control**, go to **Settings → AI helper** in NodeDesk. Read what can go wrong, choose an AI service, paste your own key from there and choose **Turn on the helper**. The page says where you get a key.
2. **On the phone or another PC**, connect and choose **AI helper**: on the phone in the toolbar, on a PC behind the three dots at the top. Write what you want. On the phone you can also speak.
3. **Watch it.** You see every step. **Stop** ends the task, and the helper pauses as soon as you click or type yourself.

Please know this before you turn it on:

- You use your own account at the AI service and pay for what the helper does. A task with 20 steps costs roughly 2 to 65 US cents, depending on the model. After each task the helper tells you about how much it was.
- While it works, pictures of the whole screen go to the AI service. At any other time none do. [Privacy](https://berkkarabacak.github.io/nodedesk/privacy.html#helper)
- It can make mistakes, and websites, mails or documents can try to trick it. It is told to ask before it sends, buys, deletes or installs something and never to type passwords, but that is not certain. Close what it must not see or touch, and watch it. [What to think of](https://github.com/berkkarabacak/nodedesk/blob/v2.12.0/docs/security.md#the-ai-helper)
- It cannot use the lock screen, permission questions or programs that run as administrator.
- Both devices need 2.0.0-preview.5 or later. With an older one everything else works as before, and the button for the helper is not there.

### New in 2.0.0-preview.4: clicks that keep working

- **Clicks and keys could stop working while the picture went on.** That happened when a window of a program that runs as administrator, such as the Task Manager, was in front on the PC that you control. Windows then keeps away everything that NodeDesk sends, on the whole screen, and connecting again did not help. Now NodeDesk steps in front by itself, and everything next to the windows of such programs keeps working.
- If you click or type in such a window, NodeDesk tells you why nothing happens.
- If your device stops drawing new pictures without saying so, NodeDesk notices it within two seconds and goes on.

The first one needs 2.0.0-preview.4 or later on the PC that you control, the other two on both devices.

### New in 2.0.0-preview.3: files

- **Send files to your PC.** On the phone, tap **Send files** in the toolbar and choose one or more. On another PC, drop them on the picture. They land in the Downloads folder of the PC that you control, and it shows a message.
- **Get files from your PC.** Copy them there as usual, for example with Ctrl+C. A small bar with the name and size appears on your device. Press **Save**, and they are in your Downloads folder. Nothing is sent before that.
- You see how far it is and can cancel. If something goes wrong, NodeDesk says what. The picture goes first, so you can keep working meanwhile.
- Folders do not work yet. Pack them into a zip file first. Saving on the phone needs Android 10 or later.
- Both devices need 2.0.0-preview.3 or later. With an older one everything else works as before, and the buttons for files are not there.

> **Coming from 2.0.0-preview.2 on the phone:** the phone app has a new permanent key, and Android does not install it over the old one. Remove NodeDesk from the phone once, install this version and sign in again. Since 2.0.0-preview.3, new versions install over the old one. The PC needs nothing like that.

### New in version 2

- All devices that are signed in with your Google account see each other. The list of them and your settings are in a hidden folder of your own account. NodeDesk sees only this folder and your e-mail address there. There is no server of NodeDesk.
- Everything is in NodeDesk itself: the picture, sound, pointer, keyboard and clipboard. Connections are encrypted and go straight from device to device where the networks allow it.
- It works at home and from anywhere else, also over mobile data.
- NodeDesk starts with Windows and stays next to the clock. Its icon changes and a message appears when a device connects or is added, so nobody watches you without your knowing.
- The switch **Allow connections to this PC** stops everything at once. **Remove** signs one device out.
- NodeDesk on the PC updates itself from now on, when nobody is using it. On the phone, it says when there is a new version, and one touch installs it.
- Voice control and Windows Remote Desktop are still there, in the settings.

### Coming from version 1

- Run the setup over the old version. It closes NodeDesk, replaces it and opens it again.
- Sign in on all your devices. Version 2 connects in a new way and does not know the devices of version 1.
- **Remove the streaming service of version 1.** If you had set it up, it stays and keeps running after the update. Devices that you connected with version 1 can still see and control the PC through it, and NodeDesk 2 neither shows nor stops them. Remove it and the private network under **Windows Settings → Apps → Installed apps**. The [notes of version 1.8](https://github.com/berkkarabacak/nodedesk/releases/tag/v1.8.0-preview.1) name both.
- Helping someone who uses another account, the file and terminal tools for the local network, and sending the microphone of one PC to another are gone. Windows Remote Desktop still brings your microphone along.

### What it cannot do yet

- Use the lock screen or answer permission questions of Windows. After a restart, somebody has to sign in to Windows once.
- Show different things to devices that use the same PC at the same time. They share its screens and its pointer.

### Tested so far

Signing in with Google, controlling a laptop from an Android phone and from another laptop, and sound work with real devices. The new things since 2.0.0-preview.11 were tried with automatic tests and a simulated phone, not yet with a real one. That includes **Speak to type**: a real voice on a real phone is still to be tried. Files were tried between two copies of the real Windows app on one laptop, and between a simulated phone and a pretended PC, in both directions. The tabs were tried in the real Windows app with two pretended PCs, and several devices on one PC with the real Windows app and three pretended devices. Pasting files and the entry in the menu of Windows were tried with the real parts of Windows on one laptop. No sleeping PC has been woken for real yet. Between real devices none of this has been tried yet. The AI helper was tried on the real screen of a laptop, but with a program that pretends to be the AI service, not yet with a real AI. The part for programs that run as administrator was tried with the mouse and the keyboard in the real Task Manager of a laptop, but not yet from another device. So begin with something harmless, and [tell us](https://github.com/berkkarabacak/nodedesk/issues) if something is odd. Mobile data, Windows 10, older Android versions and several screens have not been tried yet.

Please try it once before you rely on it far from home. [Connections](https://github.com/berkkarabacak/nodedesk/blob/v2.12.0/docs/networking.md) helps if something does not work.

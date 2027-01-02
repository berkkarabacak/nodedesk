# Security

NodeDesk lets another device see and control a PC. This page says who can do that, what protects it, and what does not.

## Who can connect

Every device that is signed in to NodeDesk with the same Google account as the PC. No other, unless you turn on [control from a browser](#control-from-a-browser).

- **Your Google account is the key to your PCs.** Whoever gets into it can add a device and control them. Use a password that you use nowhere else, and turn on [two-step verification](https://myaccount.google.com/signinoptions/twosv).
- Every PC shows a notification when a device was added to the account. If it was not you, remove the device at once and change the password of the account. Then [take the permission of NodeDesk back](https://myaccount.google.com/connections), because a new password alone does not end a sign-in. This signs out all your devices too. Sign in again on your own ones, remove every device from the list that is not yours, and look for strangers under [your devices](https://myaccount.google.com/device-activity) at Google.
- **Every device on the list can control every PC on it.** If a harmful program or a stranger takes over one of your PCs, they can use NodeDesk there to get to your other PCs. So sign in only on devices that you trust as much as your most important PC, remove those you no longer use, and turn **Allow connections to this PC** off on PCs that you never control from elsewhere. Such a PC can still control the others.
- The PC checks the device before it reads anything else it sends. Unknown devices are refused.
- Up to eight devices can see and control a PC at the same time. The PC shows a message when each of them comes, and its window says who is there. **Disconnect** there sends one of them away, or all. Whoever was sent away does not come back by itself.
- Files that are sent to a PC have a connection of their own. The PC asks the same questions before it lets one in. Up to eight can be open, and none of them sees the screen. A PC that only receives files does not count as connected: there is no other icon, only a message when the files are there.

**A PC that sleeps** can be woken by your devices. For that each of them keeps the numbers of the network cards of a PC it was connected to. They are on your own devices only, not with Google, and not in a log. If you open a PC that does not answer, your device and your other PCs send one packet for waking it to their own network. A PC sends it only for a device on your list, and only if it allows connections. Waking opens nothing: the PC then asks the same questions as always, and Windows still wants its password if it is set up that way.

**A black screen** is something for the eyes of others in the room, not a lock. Somebody at the PC sees everything again after pressing a key or after a restart, and the mouse and the keyboard there keep working.

**Sending with a right-click.** The menu of files and folders in Windows has an entry with your other devices. It leads to the same way as **Send files**, so only your own devices are in it. A program that runs in your Windows account could use it as well, but only to send something to your own devices. **Settings → Files** turns it off.

**To remove a device**, open NodeDesk on any of your devices and choose **Remove** in its menu. It is signed out and cannot connect until somebody signs in there again. On the PC where you do this, a running connection ends at once, also in the middle of a file. Your other PCs notice it when the removed device tries to connect, and after five minutes at the latest.

**Allow connections to this PC** under **Settings** turns everything off for one PC without removing a device: nobody sees its screen, and no file comes in. What this PC itself sends to others still goes out. **Sign out** does the same and takes the PC off the list. Without internet it stays on the list for now. NodeDesk says so, keeps the permission of your account until it has taken the PC off the list, and does that as soon as there is internet again. Until then the PC lets nobody in. If you give the PC away before that, remove it on one of your other devices.

**Past connections** under **Settings** shows which of your devices used this PC, when and for how long, up to 100 lines. The list is only on this PC. **Clear** empties it, and signing out deletes it. Each device also remembers when it was last connected to another one and when it last reached each PC. That stays on the device and is forgotten when it signs out.

While a device is connected, the PC shows a notification and a different icon next to the clock. **End connection** is on the main page.

## What a connected device can do

Everything that you can do at the PC with your own account: open programs, read and change files, type. Once Windows got an approval for that at the PC, it can also see and use [the lock screen](#the-lock-screen) and the sign-in screen, and permission questions if programs that run as administrator are on. Unlocking still takes the PIN or password. It can use programs that run as administrator too, once Windows got an approval for that at the PC. [You can turn that off](#programs-that-run-as-administrator). If the [AI helper](#the-ai-helper) is turned on there, a device can also let an AI do all this.

Plain text and pictures on the clipboard go both ways while a device is connected, so that you can copy on one and paste on the other. What a password manager marks as private is left out. If you connect from a PC, what you copied there last goes over at once, also if you copied it before. What was on the clipboard of the PC that you connect to stays there. A phone sends what is on its clipboard only when you tap **Paste**. A picture that comes to a PC is unpacked and packed again by NodeDesk before any other program sees it. **Share the clipboard** in the settings turns all this off, on each device for itself: what is copied there stays there, and nothing gets onto its clipboard from outside. A PC then does not offer copied files either.

Between two PCs, copied files and folders can be pasted too, in both directions. Copying sends their names and sizes and nothing else. What is in a file goes over only when somebody pastes it. The other PC can ask for the files of the last four lists and for nothing else on the disk, and only as long as the connection lasts. Names are made safe, so nothing lands outside of the folder where somebody pastes it. Copied files are not passed on to a third device.

A phone can open its keyboard by itself when you tap a field for text on the PC. For that the PC tells it that the tap went into such a field and where the field is. It never sends what the field is called or what is written in it, does not even ask programs for that, and writes nothing about it to the log. If this is turned off on the phone, the PC asks nothing.

Files are encrypted on the whole way and go only from one device of your account to another.

- **To a PC.** Every device on your list can put files and folders into the Downloads folder of a PC, or into the one that somebody chose for this at the PC, without a question there. It does not have to see the screen for that, and it does not matter whether somebody is at the PC or whether the window of NodeDesk is open. It could control the PC anyway. The PC shows a message with the name of the device.
- **To a phone.** Your PCs can put files into the Downloads folder of a phone in the same way, since version 2.5.0, while NodeDesk runs there. The phone takes files only: nobody can see its screen, control it, or read anything on it. It asks the same questions as a PC before it lets one in, and a message says who sent the files.
- **Several PCs open on the phone.** What you type, say or copy goes only to the PC that you see. What somebody copies on a PC in the background does not get to the phone. The small pictures on the cards stay in the memory of the phone and are gone when the app ends.
- **From other apps on the phone.** When somebody shares a file with NodeDesk, a person still has to tap the PC that gets it. NodeDesk refuses files of its own that another app names.
- **What that means for a stolen device.** As long as it is signed in, it can put files into Downloads on your PCs and your phone. **Remove** ends that: at once on the PC where you do it, and after five minutes at the latest on the others. **Allow connections to this PC** ends it too when you turn it off.
- **What NodeDesk does with them.** It never opens a file by itself and never replaces one that is there. When everything has arrived, it reads each file once more and compares it with what was sent. It cleans every name, so that nothing can get into another folder, and writes only into folders that it made for this delivery. Windows treats the files like those from the internet and may warn before it opens them.
- **Room.** 500 MB of the disk always stay free. What is not complete yet lies in the hidden folder `NodeDesk unfinished` in Downloads. NodeDesk deletes it when nothing more has come for seven days, when the device is removed, and when the PC signs out. It remembers for 90 days which files of such a delivery have arrived already, so that they do not come twice when the other device goes on.
- **Folders of a PC.** Since version 2.10.0 your devices can also look into the folders of a PC and get files from there, without seeing its screen. They could do that before by controlling it. The PC asks the same questions first, so **Allow connections to this PC** turns this off too. While the PC is locked, it shows nothing and gives nothing new. Nobody can delete, rename, change or open anything this way. Links, hidden things and the data of NodeDesk itself are not in the list. A hidden file inside of a folder goes along when somebody copies that folder. What was taken stands in **Sent and received** on that PC. A phone never shows its folders. Since version 2.13.0 a device can also ask for what is marked in the folder window in front or on the desktop, with the same questions first.
- **From a PC whose screen is shown.** When somebody copies files on that PC during a connection, the other device sees their names and sizes. Their content is sent only after somebody presses **Save** there. On this way a device can only ask for files that were copied, never for a place on the disk. Files that a program marks as private, and those that were copied before the connection, are not offered.
- **What stays written down.** Names of files are not written to the log. The PC keeps a list of the last 30 deliveries with their names, and of what still waits, in its own folder for data. **Clear** empties the list of what is over, and signing out deletes both.

The microphone of the phone goes through the same connection as the picture, if the PC has a virtual microphone.

- **It is on by itself** while the phone shows such a PC, like the microphone of a laptop. The phone says once what that means, and nobody is heard before Android has the permission. Whoever gave it to an older version is not asked again. The microphone goes off when the page of the PC is left, the phone is locked or the connection breaks, and comes back with the page. It stays on when the PC gets locked. If the PC is locked when the page comes back, it waits until the PC is unlocked.
- **Who hears it.** Every program on the PC that listens to the usual microphone of Windows, because NodeDesk makes the virtual one the usual one for that time. If a program listens to another microphone, NodeDesk switches that one off meanwhile, so that the program hears the phone too. So whatever can be heard near the phone can be heard there. NodeDesk itself records nothing. The log of the PC says when the microphone went on and off, and nothing about what was said.
- **How you see it.** The phone shows a green dot as long as it is on. The PC shows it in its window and next to the clock, and with a message once in a visit.
- **How you turn it off.** Tap the green dot and choose **Turn off**, or tap **Microphone**. It then stays off in later connections too, until somebody turns it on again. Putting all settings of the phone back does not do that. In the settings it can also wait for its button every time. If it should never work, take the permission away in the settings of Android, under Apps.
- **The microphone of a PC** goes over in the same way and is on by itself when you open a PC that can hear it. **Settings → Using another PC → Use my microphone on PCs I open** turns this automatic start off. Under **Sound**, it can be turned off for one PC; that choice stays for later connections and after a restart until somebody turns it on again. If the other PC ends it, only that connection is off. Only the PC used last hears it, and it is closed while nobody sees that PC or the connection is broken. As long as it is on, that button shows a coloured microphone. If this PC has no microphone or Windows does not allow it, the automatic start shows no error; **Sound** says so when somebody opens it.
- **The levels under Sound.** While somebody looks at them, NodeDesk opens the microphone of both PCs to measure how loud it is. The other PC sends only that number, not what it hears. **Sound check** on the phone does the same with the phone and the PC.
- **Afterwards** the PC gets its own microphone back, also if NodeDesk crashes: a second small process of NodeDesk waits for that.

**Speak to type** on the phone works in another way, and you choose in the settings of the phone who turns your words into text:

- **NodeDesk on the PC** (since 2.12.0). Your voice goes to that PC through the same encrypted connection as everything else. A small part of NodeDesk there turns it into text, without the internet, and sends the text back to the phone. The sound is only in memory and gone at once. Neither the sound nor the text is written down.
- **This phone.** The speech service of the phone, usually the one of Google, turns the words into text, and its own rules and settings decide whether the sound leaves the phone for that. Since 2.11.0 NodeDesk opens the microphone for that itself on Android 13 and newer and gives the sound to that service only. It is in memory for 30 seconds at most, and never in a file. NodeDesk gets the text, types it on the PC through the same encrypted connection, and writes it down nowhere. It is also used when the PC does not know your language or cannot do it.

The phone listens only while the bar for it is on the page. It stops with **Stop**, when the page is left, when the connection breaks, and after 10 minutes without a word.

**The virtual microphone** (since 2.12.0). A PC needs one so that its programs can hear a phone. NodeDesk brings it along, from another maker, and installs it only after somebody pressed the button for it and Windows got an approval at that PC. It is a driver, so it runs with all rights. NodeDesk compares its files with their checksums first, in a folder that only an administrator can change, and Windows checks the signature. It can be removed under **Windows Settings → Apps**, where it has its own entry.

## Programs that run as administrator

Some programs, such as the Task Manager, run with the rights of an administrator. Windows keeps clicks and keys of ordinary programs away from them, and NodeDesk is one. So that you can use a PC as if you sat in front of it, NodeDesk makes them work from your devices by itself (since 2.21.0). Windows has to approve that once at the PC. Where Windows is set up to approve such things without a question, it happens without one. Otherwise Windows asks when you open the window of NodeDesk. If you say no, or turn off **Settings → Control programs that run as administrator**, it stays off, and NodeDesk does not ask again.

- A small part of NodeDesk then runs as administrator while a device is connected. All it can do is click and type. It lies in the folder `NodeDesk Admin` under `Program Files`, where only an administrator can change it.
- **What you give up.** Windows keeps ordinary programs away from those windows so that a harmful one cannot take over the PC. While a device is connected, this part takes clicks from every program in your Windows account, because it cannot tell NodeDesk from another one. A harmful program that already runs there could use it to get the rights of an administrator. So turn it off if you do not need it.
- A connected device can then do what an administrator can do, for example install programs for everybody on this PC.
- The AI helper does not get these rights. The lock screen and permission questions have [a part of their own](#the-lock-screen).
- It only works in a Windows account that is an administrator itself. Turning it off, or uninstalling NodeDesk, removes this part.

## The lock screen

Windows does not show its lock screen to ordinary programs, and NodeDesk is one. So a PC that is locked cannot be used from other devices, and after a restart somebody has to sign in there first. NodeDesk changes that by itself (since 2.22.0), together with the part for programs that run as administrator and with the same approval. If you say no, or turn off **Settings → Reach this PC when it is locked**, it stays off, and NodeDesk does not ask again.

- NodeDesk then adds a small service to Windows. It lies in the folder `NodeDesk Guard` under `Program Files`, where only an administrator can change it. It shows your devices the lock screen and passes on what you type there. You still need the PIN or password of Windows. NodeDesk never saves it.
- While nobody is signed in, this service answers your devices in place of NodeDesk. For that it keeps what this PC needs to be in your account. Only Windows itself can read it, and only on this PC. It belongs to whoever used NodeDesk last on this PC. Signing out of NodeDesk, or turning connections off, deletes it.
- It lets the same devices in as NodeDesk does, and nobody else. Files, folders, the clipboard, the sound and the AI helper stay closed until somebody has unlocked the PC.
- If programs that run as administrator are on as well, your devices also see the permission questions of Windows and can answer them.
- **What you give up.** Whoever gets into your Google account, or holds your unlocked phone, can try to sign in to this PC from far away. They need your PIN or password for it, and Windows allows only a few wrong tries. Choose one that nobody can guess.
- **Also good to know.** While nobody is signed in, this service talks to the network with all rights of Windows. It lets nobody in who is not in your list, but a mistake in it would weigh more than one in NodeDesk itself. And only approve it when NodeDesk has just said why Windows asks: a harmful program that already runs in your account could put itself in its place.
- **The virtual screen** (since 2.25.0). If no screen of the PC is lit, for example with the lid closed, this service makes one that is not really there, so that the picture is quick. That takes a small driver. It runs outside the core of Windows with few rights, does not look at the picture, and takes one command: a size that the screen shall know too. Only Windows itself and administrators can send it that (since 2.26.0). Windows only takes a driver that is signed. So NodeDesk makes a certificate on each PC, signs this one driver with it, and forgets the key at once, without ever writing it down. You find it as "NodeDesk virtual screen" among the trusted certificates of Windows. Nobody can sign anything else with it. Every program of your account can ask this service for the screen and for its size, and all it gets is another empty screen.
- Turning it off, or uninstalling NodeDesk, removes what it kept for you, the driver and the certificate. The service goes with the last person on this PC who uses it.

## Control from a browser

**Allow control from a browser** is off on every PC until somebody turns it on there. Then you can also use that PC from a computer without NodeDesk, on a page of NodeDesk where you sign in with the same Google account.

- **It ends by itself.** The key of a browser lives only in the open tab. It counts for an hour at most, and no longer than the tab is open. After that you sign in again.
- **It may do less than a device.** The PC gives a browser its screen, its sound, the mouse, the keyboard and copied text, and takes nothing else from it: no files, no copied pictures, no microphone, no orders to the AI helper. The PC itself refuses these, whatever the page asks for. Programs that run as administrator and the lock screen stay out of reach.
- **But a mouse and a keyboard are a lot.** Whoever has them can click what you could click at the PC, also in NodeDesk's own window.
- **The computer in front of you has to be yours or one that you trust.** Whoever controls it can see your screen and everything that you type, also your password at Google. The page says so before you sign in.
- **To stop it at once**, choose **End connection** at the PC, or turn the switch off. Signing out on the page does it too. If the entry of a browser is taken out of the list elsewhere, the connection ends within about half a minute, as long as the PC can reach Google.
- **The way.** The connection begins over a public forwarding server and is encrypted from the browser to the PC. Over it the two agree on a direct way with keys of its own, so nobody in between can take its place. To find it, both ask a public server of Google for their own internet address. If there is no direct way, everything stays on the forwarding server.

## How signing in works

- NodeDesk asks Google for one permission: to keep its own data in your Google Drive. With it NodeDesk sees one hidden folder that belongs to it and the e-mail address of the account, and nothing else: no files, no mail, no contacts. It shows the address and keeps it only on your devices. You can [take the permission back](https://myaccount.google.com/connections) at any time. Then all your devices are signed out.
- The hidden folder holds the list of your devices: for each one its name, its public id, whether it is a PC or a phone, the version of NodeDesk, and a short number that tells whether NodeDesk was installed there before.
- Since 2.16.0 it also holds your settings and shortcuts, so that all your devices have the same. Nothing that protects a device is in it: whether others may connect, administrator rights, the clipboard and the lock of the phone are set on each device alone. So whoever gets into the account cannot change those from there. You can turn it off on each device under **Account**.
- On a PC you sign in with your own browser, so NodeDesk never sees your password. What Google gives NodeDesk for later is kept in the Windows Credential Manager. On a phone Android itself asks Google, and NodeDesk keeps nothing.
- If a PC cannot reach Google, the last list counts. So your devices can still connect then, and a device that was removed in the meantime can too until the PC is back online.

## How a connection is protected

- Every installation makes one permanent key. It is kept in the Windows Credential Manager on the PC and in the app's private storage on the phone. Its public half is the device's id. The list tells every device the ids of the others.
- Connections are encrypted from device to device with TLS 1.3 over QUIC. Both sides prove that they own their key, so nobody in between can read or change anything or pretend to be your PC. This also holds for Google: it knows the list, but it is not part of a connection.
- NodeDesk adds no firewall rule, and needs no setting on your router. If the router allows it, NodeDesk asks it for a temporary way in, because that makes direct connections more likely. Whoever arrives there without a key from your list is refused before NodeDesk reads anything from them.

## What others can see

- **Google** keeps the list of your devices in your account. It can see when a device asks for the list and from which internet address. A PC also asks whenever one of your devices connects to it, so Google can tell when that happens. It does not see what your devices send.
- **Public servers.** Two devices find each other through a public directory on the internet. If their networks do not allow a direct path, a public forwarding server passes the encrypted data on. Both are run by another company, free of charge and without a promise that they are always available. They can see the ids and internet addresses of your devices, when they are connected and how much they send. They cannot see your screen, your input, your sound, or names.
- **With a browser**, Google also sees the internet addresses of the browser and of the PC, because both ask one of its servers for them. It sees nothing of the connection itself.
- **Your own devices** tell each other which addresses they have in their networks and whether a VPN is on, so that NodeDesk can say why a connection is not direct. That goes over the encrypted connection, is not kept, and the log file has no address in it.
- **The AI service that you choose** (Anthropic, OpenAI or Google) gets pictures of the screen and what you write to the AI helper, but only if you turned it on and while it works, see [below](#the-ai-helper).
- **The makers of NodeDesk** do not see your account, your devices or what you do. NodeDesk has no server of its own and sends no usage data. Google tells them only how many requests all copies of NodeDesk make together.

## Updates

NodeDesk on Windows looks for a newer version on GitHub every 30 minutes, and when somebody presses **Check for updates**, and installs it when nobody is using NodeDesk. NodeDesk on the phone looks when somebody opens it, and loads a new version only after a touch on **Update**. Both take only a file that was signed with the key of the project and is newer than themselves. The phone proves the version before it offers it. Android also checks that the new app comes from the same maker as the old one.

Whoever has the key can run programs on your PCs, so only the last step of publishing may use it. On a phone that is not enough: the app needs a second key too. Somebody who can change the releases on GitHub but has no key can hide a new version, or offer one again that was taken back. GitHub sees the internet address of your device when it asks.

For its updates NodeDesk may ask Android to install apps, once you have allowed it. It uses this only for itself. You can take it away in the settings of Android, and turn off looking under **Settings → New versions**.

## The AI helper

[The helper](../README.md#let-the-ai-helper-do-it) lets an AI use a PC with the mouse and the keyboard while one of your devices watches. It is off until somebody turns it on at that PC and enters a key for the AI service there. The person chooses between Anthropic, OpenAI, Google, and [SkyCUA](skycua.md) on a computer that they rent.

- **It can do what a connected device can do, and no more.** It has no way of its own into files or programs, but on the screen it can open all of them.
- **It can make mistakes, and it can be tricked.** It is told to ask before it sends, buys, deletes or installs something, never to type passwords, and to take orders only from you and not from what it reads on the screen. No AI keeps to such rules with certainty, and websites, mails and documents can contain text that is made to mislead one. So close what it must not see or touch, keep it away from your bank and from accounts that matter, and watch what it does.
- **You can stop it at any time.** It works only while a device is connected and shows the PC. It pauses as soon as you click, scroll or type on that device, and **Stop** ends the task. From then on nothing of it gets to Windows. At the PC itself, **End connection** helps too: without a device that watches, the helper does nothing. After 60 answers of the AI it stops by itself.
- **All your devices can use it** once it is on, and your key pays for it. Set a monthly limit at the AI service. The settings of the helper have the link.
- **OpenAI and Google can want your yes** before a step that they find risky. The helper then does nothing of it until you answer with Yes. Any other answer, or using the PC yourself in the meantime, counts as no.
- **SkyCUA never asks** before something important, and a text on the screen can talk it into something like every other AI. So NodeDesk itself looks at each of its steps before it happens. It asks Windows what is at that place, and wants your yes before nearly every button, a double-click, Enter, most shortcuts, every command, and whatever it does not know. It lets SkyCUA type nothing into a field for a password. A program can give a button a harmless name, so this helps against mistakes more than against somebody who is clever. Whoever has the line from the setup can use the computer that you pay for.
- **What leaves the PC** goes straight to the AI service, encrypted: what you write to the helper, and while it works a picture of the whole screen after each step. NodeDesk does not send names of devices, your e-mail address or files. But whatever can be seen on the screen is in the picture. The [privacy page](https://berkkarabacak.github.io/nodedesk/privacy.html#helper) says what each of them does with it. NodeDesk asks OpenAI and Google to keep nothing of the conversation, but they still keep some of it for a while to find abuse. With Google, use a key from a project with billing: without it, people there may read what the helper sees.
- **The keys**, one for each service, are in the Windows Credential Manager of that PC. Each goes to its own service and to nobody else, also not to your other devices. Other programs that run in your Windows account could read them there. **Remove key** deletes it from the PC. If somebody else may know it, delete it at the AI service too.
- The log file says when the AI service reports an error. It says nothing about what you wrote, what the AI answered or what it did.

## Voice control

[Voice control](voice.md) is off until you start it. It understands fixed commands and works on the PC without the internet. A wake word and a spoken confirmation protect against some mistakes, but not against another person in the room. Stop it before you work with secrets.

## Windows Remote Desktop

This page of NodeDesk only starts the remote desktop program that belongs to Windows. Windows handles the sign-in, the permissions and the connection. Use it on a network that you trust and never open port 3389 on your router.

## Known limits

- The setup file and the phone app are not signed with a public certificate yet. Windows and Android warn about that. Compare the checksum on the release page.
- Nobody outside the project has reviewed the code for security.
- The streaming service of version 1 stays on a PC after the update and keeps running. Devices that were connected with version 1 can still see and control the PC through it, and NodeDesk 2 neither shows nor stops them. Remove it under **Windows Settings → Apps → Installed apps**. The [notes of version 1.8](https://github.com/berkkarabacak/nodedesk/releases/tag/v1.8.0-preview.1) name it.
- The list of past connections is a help, not a proof. Whoever controls a PC can also open NodeDesk there and clear it.
- A stolen phone that is unlocked can control your PC and send files to it. **Unlock before connecting** in the phone's settings makes that harder: the phone then asks for your finger, your face or your PIN each time you open a PC. It does not ask before it sends files, and whoever deletes the data of the app and signs in again is not asked either. Removing the phone in NodeDesk is not enough, because whoever has it can sign in there again without a password. First [sign the phone out at Google](https://myaccount.google.com/device-activity), then remove it in NodeDesk. Until then, turn connections off on the PC.
- Google could add a device to the list, because it keeps the list. Your PCs would show a notification. If you do not want to trust Google with this, do not use NodeDesk.

## Reporting a problem

See [SECURITY.md](../SECURITY.md).

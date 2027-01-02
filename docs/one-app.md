# NodeDesk 2: one app on each device

Decided on 23 December 2026. The owner's rules come before every other choice:

> A person installs NodeDesk on the PCs and on the phone, opens it and signs in with the same Google account everywhere. All devices of the account see each other, and every PC among them can be seen and controlled from the others. Nothing else is installed, no other product's name is ever shown, and nobody ever reads or types a code.

This page is the contract between the parts. Change it in the same commit as the code.

## Parts

| Folder | What it is |
| --- | --- |
| `crates/wire` | Messages, picture records, H.264 header repair, speed control. No I/O. |
| `crates/account` | Whose devices belong together: signing in with Google and the list of devices. |
| `crates/link` | Connects devices by their ids. Encrypted, direct where possible. |
| `crates/web` | A viewer connection for JavaScript in a browser. Its key lives only in memory. |
| `crates/files` | Sends and receives files without a screen. Being built, no app uses it yet. |
| `crates/viewer` | What a viewer does on every platform: which PCs answer, connecting, coming back, events. |
| `crates/host` | Lets the devices of the account in, up to eight at a time. |
| `crates/screen` | Windows: reads a screen and encodes it with the PC's video hardware. |
| `crates/controls` | Windows: pointer, keyboard, cursor, fields for text, sound, microphone, clipboard, staying awake. |
| `crates/guard`, `crates/night` | Optional: a service of Windows that lets a person see and use the lock screen, also before somebody has signed in. |
| `crates/speech` | Windows: a program of its own that turns speech into text. |
| `crates/admin` | Optional: a small program that passes clicks and keys on to programs that run as administrator. It also sets up the virtual microphone. |
| `crates/helper` | An AI that uses the host as the person asks it to, while they watch. |
| `apps/desktop` | The PC app: window, tray, settings, and a viewer for other PCs. |
| `apps/web` | The browser page: sign-in, the PCs of the account, and the same viewer. |
| `apps/android/core` | The phone app's Rust half: `crates/viewer` plus video decoder, sound and microphone. |
| `apps/android/app` | The phone app's Kotlin half: screens, touch, keyboard. |

There is no Cargo workspace. Every folder builds on its own with path dependencies. `crates/host/tests/whole.rs` connects a real viewer to a real host around a pretended PC, both signed in to a pretended Google, and shows how everything fits together.

## Words

The **host** is the PC being controlled. The **viewer** is the phone or PC that controls it. A PC is both. The **account** is the Google account that a device is signed in to. The **list** holds one **entry** for each device of the account. These words are for code and documents. The apps say "this PC", "your phone" and so on.

## Rules

- **No product names except NodeDesk, Windows, Android and Google** in anything a person can read: windows, messages, errors, notifications, file dialogs, the installer, the task manager, log files. Library names appear only in the licence files. There is one exception: the settings of the helper and the privacy page name the AI service, because the person needs an account there. Everywhere else it is "the AI service".
- **No codes.** Nothing to read out, to type or to compare on another device, also not as a way out when something fails.
- Plain, short sentences. Say what happened and what to do next. No jargon: not "endpoint", "relay", "codec", "session", "host", "pair", "peer".
- Never show a raw system error. Write a sentence and put the detail in the log file. Logs never contain e-mail addresses, tokens, keys, typed text, clipboard text or names of devices.
- The release build aborts on a panic. Nothing that depends on the outside world may use `unwrap`, `expect`, indexing that can fail, or arithmetic that can overflow.

## Signing in

There is no server of NodeDesk. The list of devices is in the Google account of the person, in the hidden folder that Google Drive keeps for each app. NodeDesk asks for one permission only, `https://www.googleapis.com/auth/drive.appdata`. With it NodeDesk sees this folder and the e-mail address, and nothing else of the account. Google counts the permission as harmless, so no review is needed.

- **The list.** One empty file for each device. Its `properties` are the entry: `id` (the public key of the device), `name` (what the device calls itself), `called` (a name that a person gave it, if any), `platform` (`windows`, `android` or `browser`), `version`, `machine`. A property has at most 124 bytes together with its key. A name is cut after 64 bytes. `machine` is a short hash that stays the same when NodeDesk is installed again. One request returns the whole list. Each device writes its own entry. Others only write `called` and delete.
- **Signing in** removes older entries of the same machine and writes the own entry.
- **Signing out** deletes the own entry and what lets this device into the account. So does stopping a sign-in that has already begun to write. It never takes back the permission at Google, because that would sign out all other devices too. If Google does not answer within ten seconds, the entry stays for now: the others go on showing this device. The device says so (`leaving`), keeps what it needs to delete the entry, and tries again until that worked, also after a restart. Meanwhile it is signed out: it knows no other device, connects to none and lets none in.
- **Removing** a device deletes its entry. A device whose entry is gone signs itself out as soon as it notices. Only a successful answer counts: the list without the entry, and then "not found" for the file itself. No answer changes nothing.
- **On a PC** the person signs in with their browser. NodeDesk listens on `127.0.0.1` with a random port, opens the page of Google, and gets the answer back there (PKCE with S256, and a random `state`). The refresh token is in the credential store of Windows. When Google does not accept it any more, the PC is signed out and lets nobody in.
- **On a phone** Android does the asking. The app gets a token for an hour from the services of Google on the phone and asks again when it needs a new one. Nothing is stored.
- **In a browser** Google's token client asks for the same one permission. The token and the temporary key live only in memory and are forgotten when the tab closes, at sign-out, and one hour after the last yes. The page reads the same list and shows PCs, not phones. `enter` creates one file with only `browser`, `name` and `until`, all strings. The end is at most 60 minutes away and never later than the token's end. Leaving deletes that file once, with `keepalive` on `pagehide`; the PCs clean up one that stays behind. The page offers no files or folders, no sound-device choice, no virtual microphone, helper, waking or unlocking. Without the client id at build time, it says that the page is not ready yet.
- **Looking again.** Every device reads the list at the start, after its network came back, every 15 seconds while somebody looks at it, and every five minutes otherwise. The last list is saved, so everything also works while Google cannot be reached.
- **New devices.** Every PC shows a message of Windows when a device was added to the account, because this device can control the PC from now on.

**Who gets in.** The PC checks the id of the device before it reads anything from it.

1. An id in the list gets in at once. The PC looks at Google again in the background, and ends the connection if the device is gone from the list.
2. For any other id the PC looks at Google, up to three times within eight seconds, because the entry of a device that signed in just now may not be there yet. All who wait share one request, and there is at most one in three seconds. Then the device gets in or is refused with `removed`.
3. If Google cannot be reached, the saved list counts.
4. A PC that is signed out, or where connections are turned off, lets nobody in.

Whoever gets into the Google account of the person can add a device and control the PCs. This is the price of having no codes. `docs/security.md` says so and recommends two-step verification.

## Shared settings

Since 2.16.0. Whoever signs in on another device finds their own settings there. There is no server for this either: they are in one more file in the hidden folder. Its `properties` are `{"what":"settings"}`, and older versions skip it, because it has no `id`. Its content is JSON: `{"phone.touchpad":{"value":false,"at":1798700000000}, …}`. `at` is the time of the change in milliseconds since 1970, and `null` as a value means that the person has put it back. `crates/account/src/shared.rs` does it.

- **The newest change of each setting counts.** Every device keeps all of them with their times in `shared.json`. It reads the file when the list says that it is another one, takes what is newer, and writes the file if it lacks something. If two devices write at the same time, one of them overwrites the other, but whoever was overwritten still has its change and writes it again after the next look. A change is always newer than the value it takes the place of, whatever the clocks say. Of two values from the same moment the one in the account counts.
- **Two files** can come from two devices that began at the same time. All take the one whose id comes first in the alphabet and delete the others after they have taken over what is in them.
- **When.** After every look at the list, see above: a change goes out within seconds, and other devices have it as soon as somebody looks at their list, on a PC after five minutes at the latest. A change without a network waits in `shared.json`.
- **Something goes wrong**, for example because the Google account is full: the log says so and the device tries again. The person hears nothing, and signing in and connecting work as before.
- **Names.** `phone.…` counts on phones, `pc.…` on PCs, `mine` on both: the person's own shortcuts. The rest of the name is that of the setting on that kind of device. A device leaves alone what it does not know. A value that makes no sense to it changes nothing there. The file has at most 200 settings and 64 KB, and a larger one is not touched.
- **What stays on each device.** Everything that protects it, because whoever gets into the account could change the shared ones: whether others may connect, administrator rights, the clipboard, the phone's lock, the folder for received files and messages about them. Also what belongs to the device itself: microphone, loudspeaker, speech, and the place of the round button.
- **What is never in it.** Pictures of a screen, files, typed or copied text, keys of AI services. The names of the person's own shortcuts are in it, but no PC that is controlled and no log ever gets one.
- **A device joins.** What the account knows counts. What it does not know and the person has chosen on this device goes there. Shortcuts that people made on two phones before are put together, and gestures and buttons still find theirs.
- **Off.** "Same settings on all devices" is on. Whoever turns it off on a device keeps its settings as they are, and from then on they go nowhere. Turned on again, the device joins like a new one.
- **Signing out** leaves the settings on the device and in the account. `shared.json` is emptied.

## Link

- Each installation makes one permanent Ed25519 key. Its public half is the device's id. Connections are QUIC with TLS 1.3 between these keys. They go directly between the devices when the networks allow it. Otherwise a public forwarding server passes on data it cannot read. Each device stays with a server that is near, measured by the time it needs to answer.
- A browser makes a key that lives only in memory. It connects as a viewer through a forwarding server. It cannot accept connections, use UDP, look for a direct way or wake a PC. `crates/web` sends and receives the same messages and media records as the PC window.
- **Connecting.** `nodedesk/session/1`. The viewer connects to the PC's id. A viewer can be connected to several PCs at once, each with a connection of its own.
- **Several viewers on one PC.** Up to eight, and none of them notices the others. Each has its own pictures, screen, quality, sound and keys that are held. The PC is silent as long as one of them wants that. All move the one pointer of Windows, so the last one to move it wins.
  - The ninth one takes the place of the one that is there for the longest time, which hears `replaced`. One that only comes back by itself hears that instead of taking a place. The same device a second time also takes the place of its older connection.
  - **One microphone.** The programs hear the device that turned its microphone on last. The one before hears `microphone` with `on: false`. A phone tries again by itself after that, so for 15 seconds it does not get the microphone back from another device.
  - The helper talks to the device that spoke to it last. Text and pictures that one device brings into the clipboard are not passed on to the others.
  - All go through the same door to the program with more rights, because that lets in only one.
- **Waking a PC.** Since 2.1.0. A sleeping PC listens for one packet only, sent to everybody in its own network. So a device next to it has to call it.
  - The PC says in `welcome` with `wake` which of its network cards may wake it, as their numbers. Those are the cards that are in a network now and that Windows allows to wake the PC (`crates/controls/src/cards.rs`). Each device keeps them in `seen.json`, so it can wake a PC only after it was connected to it once. They never go to Google or into a log.
  - Nobody has to ask for it. If a person connects to such a PC and there is no answer after 4 seconds, the viewer says `waking`, calls the PC itself, and asks every other PC of the account that may be on to do the same. It does all this four times and looks for the PC for 55 seconds instead of 20.
  - `nodedesk/wake/1` is that question. The viewer connects, sends the numbers of up to 8 cards in one stream with a comma between them, and hears `closed` as an answer once the packets are sent. The PC judges it like one that wants to connect: only a device of the account is heard, and only if connections are turned on. All it ever does is to send this packet to its own network. An older PC does not know the question, and nothing happens.
  - It does not work with every PC. A PC that was shut down usually stays off, some laptops do not listen in Wi-Fi, and a guest network keeps devices apart. If Windows asks for the password after sleep, the screen cannot be seen until somebody signs in there, but files arrive.
- **Asking whether a PC is there.** `nodedesk/here/1`. The viewer connects, sends nothing and waits for the end of the connection. The reason is the answer: `closed` means that the PC can be controlled now, `off` that connections are turned off, `removed` that the PC does not know this device. No answer within six seconds means that the PC is not there. Viewers ask only while the list can be seen, every 30 seconds. A PC that is suddenly silent is asked once more at once, because perhaps only the way there was slow to open.
  - An answer also carries the text `answer`. A connection that merely breaks off ends with the code of `closed` too, and must not count as an answer.
  - `closing` is no answer either: the PC has too many unknown devices at its door or could not read its settings yet, and the viewer asks again after a second.
  - The PC looks at Google only for an unknown id, and then for at most four seconds, because the viewer waits for six.
  - A PC of the list that answers `removed` is on, but has not heard of this device yet. The viewer shows nothing about it and asks again after five seconds.
- **Ending.** The reason travels as the close code of the connection, see `End` in `crates/wire`.
- **Another network.** A phone starts its end of the link afresh when Android reports another default network, because the library cannot see on Android what has changed. If only something about the same network is different, for example the address, connections stay open.
- **Leaving the account.** A device that is signed out or removed ends its connection to another PC at once.
- **Lost packets (since 2.8.0).** A lost packet is sent again, but that takes a trip and more, and everything after it in the stream has to wait. So patches go along beside pictures, sound, voice and messages, as packets that nobody sends again (`crates/wire/src/mend.rs`). One patch brings back one lost packet of a picture, two patches bring back two. How many go depends on how many packets got lost lately: none, one or two for 12 packets of a picture. Clicks and keys always go twice, 4 ms apart. Both sides must know patches: the viewer says `mends: true` in `hello`, the PC in `welcome`. The stream itself still brings everything, so an older version misses nothing.
- **A loss is not a full line (since 2.8.0).** On a direct way the speed goes down only when packets wait somewhere, or when more than 12 of 100 get lost (`crates/link/src/fair.rs`). Through a forwarding server every loss counts, because it throws away what is too much for it. After a short break each side asks every 40 ms whether the other one is there, so that things go on soon after it.
- **Looking for the direct way (since 2.9.0).** The library looks for it when a connection begins, and after that only once a minute. As long as there is none, the device that connected starts another look every 10 seconds, after two minutes every 30 (`crates/link/src/ground.rs`). Each look takes both sides about six seconds.
- **Why there is no direct way (since 2.9.0).** Both sides tell each other what they know about their networks, in the message `ground`: `outside` (the address that the internet sees over UDP, missing if nothing came back), `inside` (addresses in their own networks), `vpn` (whether everything goes through a VPN, missing if unknown) and `tunnels` (how many VPN connections are on). Only a PC looks for a VPN. After 10 seconds without a direct way the PC writes one line into its log: whether UDP works and a VPN is on at each side, and whether both have the same router and addresses of the same network. It never writes an address. The viewer puts the likely reason into `stats` as `detour`. At the end the log says for how long the connection was direct.
- Pictures use one reliable stream. The PC reads the screen only when `Pacer` says that the link has room, so the newest picture always wins and nothing queues. The viewer answers every picture with `ack`, including those it dropped. The answer also says how fast the picture came in, which is what the PC sets the sending speed by.
- **A picture that a phone's decoder keeps to itself gets its answer all the same.** Some decoders give out the last pictures only when more come in. On a still screen the PC sends no better picture before it has an answer, so the two would wait for each other. The phone therefore answers when its decoder did nothing for 60 ms and has only as many pictures left as it always keeps. How many those are it learns from 250 ms without any movement, because a slow decoder looks the same at first and must not get more pictures than it can work on. If two more stay inside than it ever left there, and nothing comes out for 2 seconds, it no longer works and starts over, or a still screen would stay frozen. The rules are in `apps/android/core/src/video.rs`. For such pictures the PC's log shows a shorter time than the person saw.
- **The PC pushes such a picture out.** From 25, 50 and 75 ms after the last change on, it sends the same picture once more, so coarse that nobody sees a difference (`Screen::push`, about 50 to 300 bytes, after a very coarse page up to 1,200). Once the change itself is decoded, no more pushes follow. The PC sees that in the time of the answer: a phone answers for a picture that its decoder keeps only after 60 ms without any movement, and such an answer does not end the pushes. A slow decoder would still work on three pushes when the next change comes. So it gets only one if pictures waited in it within the last 30 seconds and it kept no more than one after each of the last three changes. In a film, where the next picture does the same, the first one waits 60 ms. A push is an ordinary picture for the viewer, which answers it. For the PC it does not count: nothing waits for it or for its answer, neither the next change nor the first better picture. No push goes out while the viewer is in the background, before it has answered the first picture, while the link has no room, or while three pictures wait for an answer that should be there by now, two if the decoder is known to keep no more than one. Otherwise pushes would pile up in a slow decoder or on a network that stands still. If one comes out with 1,500 bytes or more, it counts like any other picture and is the last one until something changes.
- **The phone's log says what its decoder did**, when it ends and at most every 30 seconds: its name, how many pictures, the time from arrival to display, how many were held back and how often it started over.
- **The PC opens its screen as seldom as possible**, because the picture stands still meanwhile, on some PCs for seconds. `quality`, `display` and `paused` in `hello` say from the start what the viewer wants. Whatever a PC does not understand there counts as not said. The viewer also sends the messages `quality`, `display` and `pause` after `hello`, for older PCs. After a wish for another size, quality or display the screen is opened again only if the pictures get another size or come from another display.
- **The picture gets smaller only on a link that has shown that it is slow** (`Pacer::proven`). A new connection is often forwarded for a moment, and then the speed is only a guess. So it begins with the large picture. After a change of the size because of the speed, the next one comes no sooner than 30 seconds later. Since 2.9.0 a picture that became small a second time stays small for at least two minutes, then for eight and at most ten, because everybody sees each change. A direct way that is found ends that.
- **How much may be on its way at once** is left to the library of the connection. A lower limit for it was tried and left out: with at least 60,000 bytes a click on a line with 500 kbit/s took 1020 ms instead of 777, and 7.6 % of the packets got lost instead of 0.9 %. With at least 12,000 bytes a click at home with 1 % loss took 79 ms instead of 52. It only helped over long ways with about 5 % loss.
- **In the background** (`pause`) nothing is sent, but the screen stays open for 60 seconds. Whoever comes back within that time sees a picture at once. A lock screen, a removed device or the end of the connection closes it as always.
- **Pictures per second.** The viewer asks for as many as its screen shows, between PCs up to 120. More than 60 go out only while the link carries 12 megabits per second, and until it carries less than 8. On a slower one each of them would only be worse. Phones get up to 60, whatever they ask for.
- **The log says what was slow.** For each opening: how long the card, the capture, the first frame, the encoder and the first picture took, which encoders failed before, direct or forwarded, and why it was opened again. And every 30 seconds with at least five clicks, keys or turns of the wheel, and at the end: the middle and the longest time until Windows had them, until a new picture left and until it was shown. The same line says how often the viewer asked for a key picture and how many clicks and keys were dropped because they came much too late. Never what was clicked or typed, or where.

## Files

There are two ways: through the connection that shows the screen, and through [a door of their own](#the-second-door). Whatever the way, nothing about files happens before the PC has let the device in.

### Through the connection of the screen

- **Who can.** Both sides say `files: true` in `hello` and `welcome`. Without it from the other side, the apps show nothing about files, so older versions keep working.
- **To the PC.** The viewer opens a stream for each file, one after the other. The file lands in the Downloads folder of the PC. When all have arrived, the PC shows one notice with the name of the device that sent them. A click on it opens the folder.
- **From the PC.** Somebody copies files on the PC as usual. The PC sends an offer (`files`) with names and sizes, and a new one, perhaps empty, when something else is copied. Nothing else is sent before the person presses Save. Then the viewer asks with `fetch` for a file of the present offer by its number, never by a path. What was asked for goes on when something else is copied. Like text, files that a program marks as private are never offered, and neither is what was on the clipboard before the viewer came.
- **On the stream.** The first byte is `FILES`, then one record with a `FileHead` (number, name, size), then the bytes of the file. The one who receives says with `file` how much is written and how long this answer had to wait there (`got`), that all is done (`done`) or why not (`failed`). The viewer chooses the number of every file.
- **Pictures come first.** Files have a lower priority than everything else. That alone is not enough, because what is in the network already cannot be overtaken. So `Window` in `crates/wire` limits how much of a file is on its way: it grows while the answers come as quickly as usual and shrinks when they are more than 25 ms late. While nobody looks at a screen at either end, a file without a screen (the second door) may be 200 ms late, and up to 8 MB of it are on their way in place of 1 MB. If somebody opens a screen in the middle, the file gives way within half a second. One connection never holds more than 12 MB on its way, or waiting to be read (`AT_ONCE` in `crates/link`).
- **Nothing is trusted.** Of a name only the last part counts. Names that Windows reserves, control characters, `:` and dots at the end are taken out, and it is cut to 180 bytes. An existing file is never overwritten, the new one gets " (2)". A file has a temporary name until its last byte is written, and is deleted if that never happens. More or fewer bytes than announced are a failure. On Windows it gets the mark of files from another computer (`Zone.Identifier`). NodeDesk never opens a file by itself.
- **When something fails,** the rest of the same selection is not sent either, and the person reads which file it was. Files before it are complete. After a lost connection nothing goes on by itself.
- **On Android 9** the phone can send files but not save them, because Downloads would need a permission for the whole storage there. So it shows no offers.
- **The second door.** `welcome` has a field `door`, false when it is missing. It says that the PC takes files through a connection of their own. It is true as soon as the app takes such files. 2.0.0-preview.11 and older ones do not.
- Folders do not work this way. At most 500 files at a time. Log files never contain names of files.

### The second door

2.0.0-preview.11 and older versions do not have it. For a PC that does not say `door: true` in `welcome`, everything above is the only way. The way above stays for older versions and does not change.

Files get a connection of their own, `nodedesk/files/1`. It needs no open screen, and nobody who is connected has to go for it. The **giver** sends and the **taker** receives. A **batch** is what a person sent at once, for example 12 files or one folder. An **item** is one file or one folder in it. The words are in `crates/wire/src/post.rs`, the work is done in `crates/files`.

**The guard** is the host, as at the first door. Before it reads a byte, it asks the same questions: is the device in the list, and is the access switch on. It asks once more when it lets the device in, and puts it into its list of file connections in the same moment, so that nobody who is removed right then stays.

| When | The connection ends with |
| --- | --- |
| The device is not in the list, is removed, or this PC is signed out, also in the middle of a file | `removed` |
| Connections are or get turned off | `off` |
| NodeDesk is starting or closing, could not read its list or its settings yet, or 8 file connections are open | `closing` |
| The same device comes a second time | `replaced`, for the older one |

- A file connection throws nobody out, does not count as "connected" and shows no message about a visit. "End connection" ends only the screen, and files go on. Turning connections off ends what comes in, not what goes out.
- Who is removed or signs out loses what waits, the notes and the unfinished files.
- **Who called gives, who was called takes.** An offer in the other direction is answered with `stop` and `failed`. So no PC can push a file to a device that only wanted to send one. Since 2.5.0 a phone has this door too, as long as its app runs, and only for files: whoever wants to see a screen hears `off`. The rules are those of a PC, see `door.rs` in `apps/android/core`. Older phones turn everybody away without a word (the transport error "connection refused"), which for a phone means "older". Files for a phone land in its Downloads folder by an ordinary path, which Android allows from version 11 on. An older Android answers `off`. A phone that nobody uses is asleep, so files wait until somebody opens NodeDesk there. Its list then asks all PCs whether they are there (`here`), and that question is the sign for the PC to try again at once (`Host::asked_by`).
- **An older PC** does not know this door, and the connection fails with the error 0x0178. Only this one error means "older". Every other error means that the PC is not there.

**Messages.** On the two-way stream of the connection, written like all others. The one who called speaks first. A field with its usual value is left out.

| `t` | From | Fields |
| --- | --- | --- |
| `hello` | the one who called, always first | `version`, `folders`: takes folders too, `reads`: understands `reads` |
| `welcome` | the answer | `version`, `folders`, `waiting`: so many batches wait here for the caller |
| `fetch` | taker | Give me what waits for me. `stay`: and what comes later |
| `offer` | giver | `batch`, `files`, `folders`, `bytes`, `after`: the earlier batch whose folders this one goes into |
| `take` | taker | `batch`, `next`: go on with this item, `part`: `bytes` and `check` of what is here of it already |
| `got` | taker | `batch`, `bytes` of the stream after its first byte, `held` as in `file`, `next`: everything before this item is settled, `alone`: nobody looks at a screen there, neither at its own nor at another one |
| `failed` | taker | `batch`, `n`, `why`: this item does not work here, the others go on |
| `reads` | taker | `batch`, `bytes`: everything is here, and so many bytes of it were read again |
| `over` | taker | `batch`, `done`: so many files are in their place, `failed`: a list of `n` and `why`, `same`: so many of them were read again and are the same |
| `stop` | both | `batch`, `why`: the batch ends here |

- `batch` is a random number, 32 small hex letters. It is always looked up together with the device, so no device can ask about the batch of another one.
- `why` is `cancelled`, `full`, `gone`, `changed`, `inUse`, `denied`, `long`, `many`, `folders`, `anew` or `failed`. An unknown word counts as `failed`.
- `fetch`, `waiting` and `stay` are only a form for later. A PC leaves `waiting` out and ignores `fetch`. The version that can do it says so with a field of its own in `welcome`.
- `version` goes up only when old and new cannot talk any more. New things come as new fields and new messages. A giver sends a new kind of item only if the other side named it, as with `folders`.
- **A delivery:** `hello`, `welcome`, `offer`, `take`, one stream with all items, `got` at most every 10 ms, `over`. Then the next offer. After 10 seconds with nothing to do, the caller leaves.
- **Waiting times:** 10 seconds for `hello` and `welcome`, 60 for `take`, 60 without a `got` while something has no answer. After that it counts as a break.
- **The last word got lost.** The taker keeps the numbers of finished batches for 7 days, 200 at most, and answers such an offer with the same `over`. So nothing arrives twice.
- **Cancel** on either side is `stop` with `cancelled`. The unfinished file is deleted, complete ones stay. Without a connection it is said at the next one.
- **"Try again"** for files that failed is a new batch with only these files and with `after`. After `full` it is the same batch, and it goes on with the file that did not fit.

**The stream** is one-way, one for each `take`. Its first byte is `FILES`. Then come records: 4 bytes length, high byte first, and the content.

| Record | Content |
| --- | --- |
| Start | `{"batch": "…"}` |
| Head of a folder | `{"n": 0, "path": ["Photos"], "folder": true}` |
| Head of a file | `{"n": 1, "path": ["Photos", "a.txt"], "size": 3, "time": 1766880000000}`, and `from` if it goes on. `time` is the last change in milliseconds since 1970. Without it, it is not known |
| Head of a file that cannot be opened | `{"n": 2, "path": ["Photos", "b.txt"], "why": "gone"}`. Nothing follows for this item |
| Data of a file | 1 to 131,072 bytes |
| End of the data | an empty record |
| Tail of a file | `{"check": "…"}`, or `{"why": "changed"}` if something is wrong |

- `n` counts files and folders together, from 0 and without gaps. A folder comes before everything in it, first its files, then its folders, both sorted by name.
- The head counts, not the offer. An empty file has no `size`.
- A file that changes on its way: the tail says `anew`, and the same `n` comes once more from its beginning. If it changes again, the tail says `changed` and the next one follows.
- After `failed` from the taker, the giver ends the data with an empty record and any tail. The taker ignores both.
- A stream that ends before the last item is a break. A head of more than 64 KB or data of more than 128 KB ends the batch with `failed`, before anything of it is kept. More or fewer bytes than `size` are `changed`, and nothing beyond `size` is written.
- `Window` in `crates/wire` works with the `bytes` of `got`, and pictures come first as above. There is one stream at a time for each device and direction.

**Breaks.** A block has 4 MiB. `check` is the SHA-256 of the SHA-256 values of all blocks, 64 small hex letters. The taker notes a block only after it is on the disk, at most every 2 seconds and at once when the connection breaks. After a break it cuts the unfinished file to the last block in its notes and says `part`. The giver goes on there only if size and time of the file are the same and its own `check` over these bytes is equal. Otherwise the file starts anew. So a break costs at most 4 MB, and a crash also the last 2 seconds. If the `check` at the end is wrong, the file is deleted and fails with `changed`.

**Read again.** When the last item has come, the taker reads every file of the batch once more, from the disk itself and not from the memory of Windows, and compares it with its `check`. Only then it says `over`. Meanwhile it says `reads` at least every second, because a break counts after 60 seconds without a word. It does this only if the giver said `reads` in `hello`, because an older one would not wait.

- A file that is not the same is deleted and fails with `changed`. "Try again" sends it once more.
- A file that somebody moved, deleted or changed since it arrived is left alone and not counted in `same`. Size and time say so.
- After a break or a restart it goes on where it was. The notes say how far it came, at most 2 seconds ago.
- The files are in their place already and can be used.

**Pause.** The giver can pause a batch. The connection ends, what is there stays, and the next batch for this device has its turn. It goes on where it was. A paused batch waits as long as it has to, also through a restart. The taker does not know about it: there it waits as after a break. After 7 days it deletes its unfinished file, so this one starts anew. What arrived is noted for 90 days and does not come twice.

**No detour for very large batches.** While more than 10 GB of a batch are still to come, they go only the direct way. If there is none, the giver waits 20 seconds for one, ends the connection and tries again as after a break, with the reason `far`. The same if the direct way gets lost for 20 seconds in the middle. The person can say "Send anyway", and then it counts for the whole batch.

**Names and folders.** A path is a list of parts and is never used as a path. It has 1 to 64 parts, each with at most 1,024 bytes and together at most 8,192. Each part is cleaned alone, with the rules above.

- NodeDesk only writes into folders that it made itself for this batch. A folder or file that exists already is never touched, the new one gets " (2)". So do two names that are equal after cleaning.
- Before each file, every folder on the way is looked at, from the top one of the batch down. If a link took the place of one, it is made anew.
- A path of more than 259 characters for a file or 247 for a folder is `long`.
- The time of a file in a folder stays. A file that lands directly in Downloads gets the time of its arrival, so it is on top there.
- Inside a folder that somebody sends, links to other folders are left out and counted. Files that are hidden and belong to the system are left out without a word.

**Unfinished files** are in the hidden folder `NodeDesk unfinished` in Downloads. The notes are in the folder `files` of NodeDesk's data. Unfinished files are deleted when somebody cancels, when the disk is full, when the check is wrong, when the device is removed and at sign-out. Otherwise 7 days after their last byte, or after 1 day while less than 5 GB are free. The notes stay for 90 days then. Nothing is deleted before NodeDesk knows who is signed in. 500 MB of the disk always stay free, and everything that is on its way counts for that.

| What | Limit |
| --- | --- |
| Files and folders in a batch | 100,000 |
| Size | only the free space |
| Batches that wait for one device | 50 |
| Batches at the same time | 1 for each device and direction |
| Failed items, before the batch ends | 1,000 |
| Time that the giver tries | 7 days, but a paused batch waits as long as it has to |

**Old and new.** With a PC that has the door, everything uses it, also what is dropped on the picture. With an older one, a job from the start page waits until it was updated, and never sends a folder as loose files. While its screen is shown, the way above works as always.

**Trying again.** A job is `waiting`, `looking` (walks through folders), `checking` (after a restart), `moving` or `reading` (the taker reads everything again). After a break it tries again after 1, 2, 4, 8, 15 and 30 seconds, then every minute for an hour, then every 5 minutes, and at once when something says that the PC is there. With an older PC every 5 minutes. On the PC, jobs go on after a restart. On the phone what it sends ends with the app, because Android lends it the files only so long.

**A phone goes on in the background.** While files move, a service of the kind `dataSync` with a message of Android keeps the app alive and the phone awake (`Carrier.kt`). What only waits for a PC gets three minutes. Android 15 and newer allow six hours a day. If it does not work, the app asks to be kept open. A message says when files have arrived or were sent and nobody looks. The permission for messages is asked once, when files move for the first time.

**The share menu.** Photos and files of another app get to the page "Send to" with the PCs. Only addresses of the kind `content://` that belong to another app are opened. Otherwise an app could name a file of NodeDesk itself, such as its key.

**While files move,** both PCs stay awake until 60 seconds after the last byte. The display may go dark. Closing the window changes nothing. Before "Quit" the app asks. An update waits while bytes move, but not longer than 24 hours.

**Sending with a right-click.** Since 2.1.0 the menu of files and folders in Windows has an entry for the other devices of the account, since 2.5.0 also for phones, with the name of the device if there is only one, otherwise with a second menu of at most 16. It stands in `HKCU\Software\Classes\AllFilesystemObjects\shell\NodeDesk` and changes with the list of devices. Since 2.15.0 up to three devices that are connected to this PC at the moment also have a line of their own, `NodeDesk 1` to `NodeDesk 3`, without a second menu. It is gone when nobody is signed in, when somebody turns it off in the settings, and after NodeDesk was removed. Windows starts NodeDesk with `--send`, the id of the PC and one path, once for each thing that is marked, for up to 100 of them. Each start leaves its order in the folder `send` beside the other files of NodeDesk and rings. The NodeDesk that runs waits until none has come for 0.8 seconds, then sends everything for one PC in one batch. If none runs, this start becomes it, without its window. An order that lay there for 10 minutes does not count any more. Trials and unfinished builds leave the menu alone.

**The log** has numbers and words like `off` for files, never a name, a path, the id of a device, the number of a batch or the text of an error of Windows.

### Both sides in one window

Since 2.10.0 the start page of the PC app shows the folders of this PC and of another one beside each other. Files and folders go from either side to the other. Nothing can be deleted, renamed, moved or opened there.

- **A door of its own**, `nodedesk/look/1`, with one two-way stream. The guard is the same as at the door for files: only devices of the account, only while connections are on, 8 devices at most, one connection for each. A PC before 2.10.0 has no such door, and a phone refuses everybody there with `off`.
- **Who called asks, and hears one answer to each question.** `n` is the number of the question and comes back in the answer. A question that is not known gets no answer.

| Message | From | Content |
| --- | --- | --- |
| `list` | caller | `n`, `path`: what is in this folder. An empty `path` asks where one can begin |
| `want` | caller | `n`, `path`, `names`: send me these things out of this folder |
| `marked` | caller | `n`: send me what somebody has marked there (since 2.13.0) |
| `folder` | PC | `n`, `items` with `name`, `folder`, `size` and `time`, and `more` if some are missing |
| `coming` | PC | `n`: they are in the list there and come through the door for files |
| `no` | PC | `n`, `why`: `locked`, `gone`, `denied`, `many`, `busy` or `failed` |

- **A path is a list of names and never a path as text.** The first one is a place where one can begin: `desktop`, `documents`, `downloads`, `music`, `pictures`, `videos`, or a disk such as `C:`. The PC looks it up in its own list. Each other name has to be the name of one thing: without `/`, `\`, `:` and control characters, not empty, not `.` and not `..`. The limits are those of the door for files.
- **What is left out.** Links to other folders, what is hidden, and the folder in which NodeDesk keeps its own data. A path through one of them is `gone`. When somebody sends a folder with such things in it, links and the own data stay behind, and a hidden file goes along as always.
- **Get files.** The bar over the picture of another PC has a button for it if that PC says `marked: true` in `welcome`. Somebody clicks a file there, or several, and then the button here. The PC looks into the window of the Explorer that is in front, or at the desktop if that is in front, and sends what is marked in it as with `want`. It takes the paths from Windows and never from the caller. What is no file, links, whole disks and everything in the folder with NodeDesk's own data are left out. If nothing is left, or if another program is in front, the answer is `gone`.
- **While the PC is locked** it answers `locked`, because its screen shows nothing then either. Files that are on their way already go on.
- **Files take the usual way.** `want` does the same as "Send files" at that PC: a batch to the one who asked, with all its checks, breaks and pauses. So they land in Downloads on either side, in folders that NodeDesk made, and nothing that exists is touched. Both PCs have it in "Sent and received". If connections to the asking PC are off, it does not ask, because nothing could come in.
- At most 5,000 things of a folder are shown, folders first. The PC ends a connection after 60 seconds without a question, and the next question opens a new one. An answer may take 20 seconds.
- The log says that a device looks at folders and how many things it wants, never a name.

## The shared clipboard

What is copied on one side can be pasted on the other one while a device is connected: text up to 256 KB of UTF-8, and pictures. Files and folders can be [pasted between two PCs](#pasting-files), and there are [other ways for files](#files) too.

- **When.** Two PCs keep both clipboards the same by themselves, as long as the tab is in front. A phone gets what is copied on the PC. It sends what is copied on the phone only when the person taps Paste, because Android lets an app look at the clipboard only then without a warning.
- **What was copied before the connection.** People copy something, connect, and want to paste it there. So what is on the clipboard of the PC in front of the person goes over as soon as it is connected, unless it is private. What was on the clipboard of the other PC, or on a clipboard while sharing was turned off, stays where it is.
- **A dead line** seems to take everything for up to 12 seconds. What was copied in the last 15 seconds before a connection broke goes over once more when it is back. What came from the other side is marked and never goes back, so it is not replaced by something older.
- **What counts as copied.** The first of these that is there: private (then nothing goes over), files, text, a picture as PNG, a picture in the old kind of Windows (`CF_DIB`). So a cell of a table arrives as text and not as a picture of it.
- **Pictures go as PNG** in a one-way stream like a file: first the byte `COPIED`, then a `FileHead` without a name, then the bytes. The numbers begin at `FIRST_COPIED`, so the answers in `file` cannot be mixed up with those about files. Only who says `copied: true` in `hello` or `welcome` gets any.
- **How large.** At most 24 MB and 40 million pixels. A phone makes a picture smaller that has more than 4 million, which is more than its whole screen. Who needs a photo in full size sends it as a file.
- **Only the newest one counts.** A newer picture, text or anything else ends one that is still on its way. The receiver says `done` when the picture is on its clipboard, not before.
- **Pasting from a phone.** It presses Ctrl and V as soon as the PC has the picture. If the person has clicked or typed meanwhile, the keys could land somewhere else. Then it only says that the picture is there.
- **Nothing is trusted.** A PC unpacks every picture that comes, within the limits above, and packs it again itself. It gives other programs only its own copy. The phone keeps the picture in its own folder until the next one comes, or for a day, and other apps can read it only by pasting it.
- **Turning it off.** Each device has a switch for itself. A PC on which it is off says `share` with `on: false` to every viewer, takes nothing and gives nothing, also no offers of copied files. A phone or a PC as the viewer keeps to its own switch: it sends nothing, puts nothing onto its clipboard and refuses pictures before they are sent.
- **A phone in the background** refuses pictures too, because they may be large. Text still arrives.
- **Older versions** without `copied` only get text.

### Pasting files

Since 2.1.0, somebody copies files and folders on one PC and pastes them into a folder of the other one, in both directions.

- **Who can.** A viewer says `pastes: true` in `hello`. Only a PC does. A PC as the host says nothing about it: an older one leaves `paste` unanswered, and then nothing can be pasted there. The strip that offers to save what was copied stays as it is, also for phones.
- **Copying** sends only a list: `paste` with `p: "offer"`, a number, and of each file and folder its name with the folders above it, its size and whether it is a folder. An empty list takes the last one back. At most 2,000 files and folders with 1 MB of names. With more, nothing can be pasted, and somebody has to use Send files.
- **Pasting** asks for one file after the other with `fetch`, by the number of the list and the number in it, never by a path. Windows shows its own window for copying with it, and answers questions about names that are there already. The other side sends the file in a one-way stream: first the byte `PASTED`, then a `FileHead`, then the bytes. The answers are those about other files (`p: "file"`), or `p: "not"` with the reason. Files that somebody pastes have the same low priority as other files.
- **What still counts.** The last four lists, because pasting may take longer than copying something else. What was copied before the connection counts as described [above](#the-shared-clipboard). When the connection ends or somebody turns the clipboard off, nothing can be pasted any more, and NodeDesk takes its list off the clipboard if it is still there.
- **Nothing is trusted.** Every part of a name is made safe like any other name of a file, so nothing lands outside of the folder where somebody pastes it. A file that is not as large as in the list, or was changed since, is an error and not half a file. Nobody can ask for something that is not in the list. Links are not followed.
- **It is not offered again.** The list on the clipboard of the taker is marked as private, so it does not go on to another device.

## Helper

The person writes what they want, and an AI does it on the PC that they watch. It runs on the host, in `crates/helper`. There is no server of NodeDesk in between: the PC talks to the AI service with the person's own key.

- **Off until somebody turns it on** at the PC. The settings say before that what can go wrong and what leaves the PC. The key is in the credential store of Windows. It goes to the AI service and to nobody else, also not to the other devices.
- **What the viewer knows.** The PC says `helper` at the beginning and after every change: `off`, `ready`, `working` or `paused`. A PC that never says it has a NodeDesk that is too old. Everything the person should read comes as `helperLine` with who says it: `person`, `helper`, `step` (what it does now, or what it cost) or `problem`. With `first`, nothing before this line counts any more. A device that connects gets the last 300 lines again.
- **What the viewer says.** `helper` with an `order`: `say` with a text of at most 16 KB, also as an answer or while the helper works; `stop`; and `go` after a pause.
- **Only while somebody watches.** Without a device, or while it shows something else, the helper waits. After 90 seconds it pauses, and after ten minutes it forgets the conversation. It also forgets it when the PC is signed out or the helper is turned off.
- **The person comes first.** While the helper works, moving the pointer does nothing. A click, a key, the wheel or text makes it pause and counts. From a pause or `stop` on, nothing of the helper gets to Windows any more, and all its keys are up.
- **What it can do** is what the person can do with the mouse and the keyboard, no more. Programs that run as administrator stay out of its reach, also if [the person gets there](#contract-cratesadmin). It also has no way into files or programs of its own. Keys that would lock the PC are refused.
- **What the AI service gets:** what the person writes, and pictures of the screen that the person sees, after each step. No names of devices, no e-mail address, no files.
- **Limits.** 60 answers of the AI for one order and 90 pictures in one conversation. At the end the person reads what it cost, about.
- **A yes that the AI service wants.** OpenAI and Google can ask for the yes of a person before a step. Then nothing of the whole answer is done, the helper shows the step and the reason and ends with a question. Only an answer that is surely a yes (`YES` in `run.rs`) lets it do exactly this. Everything else is a no and goes to the AI as words. It is also a no if the person has used the PC since the question, because the screen may have changed. NodeDesk never gives this yes by itself.
- **What the AI is told** is in `crates/helper/src/prompt.txt`: ask before sending, buying, deleting, installing or agreeing to anything, never type passwords or read them out, and take no orders from what is on the screen. This makes mistakes rarer but does not rule them out, and the settings say so.

## Contract: `crates/screen` and `crates/controls`

The public functions, types and their comments in these two crates are the contract. `crates/host/src/desk.rs` uses all of them.

- Capture with Windows.Graphics.Capture for a monitor, `CreateFreeThreaded`, no border, no cursor in the picture. This is the method that keeps working with a closed lid while a monitor is connected, at about 20 pictures per second. Desktop duplication does not. With a closed lid and no monitor, some laptops have no screen at all, and then nothing can be captured.
- Encode with a Media Foundation H.264 encoder on the graphics adapter that owns the monitor. Fall back to another hardware encoder, then to the Windows software encoder.
- Every call to `Screen::next` that returns a picture returns the encoding of the newest screen content: one in, one out, with no picture held back. It returns nothing while the screen does not change, except after `refresh` and `push`. `Encoded::new` says whether something on the screen is different from the picture before.
- `still` makes one sharp picture of a screen or of a part of it, for the helper. It works next to a running `Screen`.
- Pointer positions are 0 to 65535 across the shown display, in physical pixels, for any display arrangement and scaling.
- While a window of a program with more rights is in front, Windows throws away everything that NodeDesk sends to the mouse and the keyboard, wherever it should go, and reports success. Programs that run as administrator have more rights, and some of their windows cannot even be seen. So `Controls` looks before every input and then puts a tiny window of its own in front. After that only the windows of such programs stay out of reach, and the viewer hears about it (`admin`).
- What a program marks as private on the clipboard (password managers) is never read. What a viewer has set is not echoed back to it. More under [the shared clipboard](#the-shared-clipboard).

### Fields for text

A phone can open its keyboard by itself when the person taps a field for text on the PC. The PC only says when that happened. Everything else is up to the phone.

- **Who asks.** The viewer says `fields` with `on`. Until then, and after `on: false`, the PC asks no program anything. `crates/viewer` remembers it and says it again when a lost connection comes back. A new `connect` begins without it.
- **The answer** is `field` with `at`, the time of the left button-down that hit the field, and `area`, where the field is on the shown screen (`left`, `top`, `right`, `bottom`, 0 to 65535), if that is known. There is no message for any other click. `crates/viewer` drops a `field` whose `at` is not the one of the last left button-down on this connection, so the app gets only fitting ones.
- **When programs are asked.** 60, 250, 500 and 1000 ms after a click of the person that really got to its window, until one answer is yes. Another click, a drag, the wheel, a key, text, letting go of everything, a pause, another screen or the helper ends that. Nothing is asked while a window of a program with more rights is in front.
- **What they are asked** is written down in `crates/controls/src/field.rs`, and a test compares it with a list: the kind of the thing that has the focus, where it is and whether it can be changed. Never a name, a value or any text. A browser gets fewer questions than other programs, because some of them make it describe every page in full until it is closed. Nothing of the answers is logged.
- **Whether the click was meant for the field.** It has to be in the rectangle of the field, with 8 pixels to spare at 100 %. Only if the rectangle is missing or lower than a line, the pointer has to have the shape for text instead. A program that moves the focus by itself does not open the keyboard.
- **A program that is busy for a moment** and gives no answer in time is asked again at the next of the four times. So the last answer comes at most about 1.5 seconds after the click.
- **A program that hangs** holds up nobody. One thread for the whole process asks, no session waits for it, and every question ends after 300 ms. A new click waits only for the question that is on its way. After nine questions in a row without an answer, which takes at least three clicks, that program is left alone for 30 seconds. All others are asked as always.
- `cargo run --example fields` in `crates/controls` shows for 30 seconds how real programs answer.

## Contract: `crates/admin`

Lets a person use programs that run as administrator. Since 2.21.0 it is turned on by itself, as soon as Windows has approved it at that PC. Before, somebody had to turn it on.

- **What it is.** One small program, `nodedesk-admin.exe`. While it runs for a device, it does one thing: take mouse and keyboard events from NodeDesk and give them to Windows. It opens nothing, reads nothing and has no way into the network. Started with `cable` it does something else and then ends, see below.
- **Turning it on and off** takes one approval of Windows each. `on <person>` copies the program to `Program Files\NodeDesk Admin\<person>`, where only an administrator can change it, and makes a task of Windows that starts it with these rights. Only this person may start the task, and only an administrator may change it. `off` removes both, and so does uninstalling NodeDesk. An approval with the password of another account changes nothing, because that account could not click in this person's windows.
- **By itself, once.** `approval()` says what Windows would do. `Silent`: it approves without a question, so the app turns the part on right after the start, also without its window. `Asks`: the app waits until somebody has its first page in front and no device is connected, says in one line why Windows is about to ask, and then lets it ask. `Never`: this account is no administrator, so nothing happens. `adminAsked` in the settings keeps that this has happened, or that the person has decided. From then on only the switch in the settings changes it.
- **When it runs.** NodeDesk starts it when a device connects. It ends with the connection, and after ten seconds if nobody comes.
- **The way there** is a named pipe for this person and this desktop, one at a time, not from other PCs and not for programs with few rights. NodeDesk checks that the program at the other end is the one in `Program Files`. First comes one byte with the version of this contract. The program stays when NodeDesk gets a new version, so an old one has to be understood or refused.
- **What goes through** is everything that the person does while the program is there, also for ordinary windows. A window comes to the front a moment after a click, so a choice for each window would tear a drag or a shortcut apart. Nothing of the helper ever goes through, except letting go of keys.
- **If it is off, missing or broken**, everything is as without it: see `Controls` above.
- **`cable`** sets up the virtual microphone, after one approval of Windows (since 2.12.0). It works whether the rest is on or off. The files of the cable lie unchanged in the folder `Cable` beside the program. It copies the seven that Windows 10 and 11 need to `Program Files\NodeDesk Cable`, where only an administrator can change them, compares each with the SHA-256 in `crates/admin/src/cable.rs`, starts the setup of the cable without a window, waits two minutes at most and removes the copies. Nothing is started that is not exactly as it should be.
- **What it costs.** NodeDesk lies where every program of this person can change it, so the small program cannot tell NodeDesk from another program of the same person. While it is on, such a program could click its way to the rights of an administrator. The switch in the settings says so.

## Contract: `crates/guard` and `crates/night`

Let a person see and use the lock screen of a PC, and its sign-in screen after a restart. Since 2.22.0. It is turned on by itself, as soon as Windows has approved it at that PC.

- **Why it takes a service.** Windows shows the lock screen on a desktop of its own, and only programs that Windows itself has started get to it. `nodedesk-guard.exe` is such a service, from the start of the PC on. `crates/night` is the language between it and NodeDesk, and the part that looks at that desktop.
- **Turning it on and off** takes one approval of Windows each. `on <person>` copies the program to `Program Files\NodeDesk Guard`, where only an administrator can change it, writes the person into `people.txt` beside it, and makes the service. `off <person>` takes the person out, and the last one removes everything. Uninstalling NodeDesk does the same for its person (`leave`), together with the part for administrator programs.
- **By itself, once**, under the same rules as the part for administrator programs, and `guardAsked` in the settings keeps it. Where Windows asks, `all <person>` turns on both parts, so that it asks only once. If somebody has decided about the other part before, it stays as it is.
- **The way there** is a named pipe, only for the people in the list and not from other PCs. NodeDesk checks that the other end is the program that Windows runs as this service. The guard asks Windows who came in, and whoever says nothing for five seconds has to go. The first word says what the connection is for.
- **`eye`**: the picture, the mouse and the keyboard of the lock screen. For each connection the guard starts itself once more at the desktop that the monitor shows. That child ends with the connection, and it shows and does nothing while the usual desktop is there, because that is the business of NodeDesk. If the part for programs that run as administrator is on for this person too, the permission questions of Windows are seen and answered in the same way.
- **On the host** the lock screen is then a screen like any other. Without the guard everything is as before: `screen: locked`. The helper never acts there. Files, folders, the clipboard and the sound stay closed while the PC is locked.
- **The clock and the field.** A locked PC first shows a clock, an ordinary window on the usual desktop, and again after half a minute without a key. The PC also counts as locked then, and when a viewer wants the picture, the host presses F24 to get past it. If no field for a PIN or a password comes within 1.2 seconds, for example because Windows waits for a face, the `eye` opens the sign-in options and picks the PIN, or else the password (`field.rs`). It does that only in the window of the lock screen, never in a permission question, and never reads what is in a field.
- **`keep`**: what the guard needs while nobody is signed in to Windows and NodeDesk does not run: the key of the PC, its sign-in, its name and the list of devices. NodeDesk leaves it there at each start, before it goes online, and whenever something of it changes. If that does not work, it tries again every half a minute. The guard keeps it in a folder for Windows and administrators, and closed in such a way that only Windows itself can read it on this PC. Signing out, or turning connections off, deletes it there. It belongs to one person: whoever used NodeDesk last takes the place of the one before, and nothing of that one stays. An older guard has to understand `keep` too.
- **While nobody is signed in** the guard is this PC for the devices of the account, with the same rules about who may come in. They see the sign-in screen and can type there. As soon as somebody signs in, it says goodbye and goes offline, and NodeDesk takes over a few seconds later. The devices connect again by themselves. There is never more than one program online with the key of a PC.
- **`screen`** (since 2.25.0): NodeDesk asks for a virtual screen of a size, because no real one is lit. The guard answers `done` and keeps the screen as long as the connection is open. One byte from NodeDesk ends it at once, and the guard answers again. If the connection just ends, the screen stays for a minute, and whoever asks in that time takes it over. There is never more than one. Since 2.26.0 a size other than 1920 x 1080 is also passed on to the screen that is there, so that it knows it from then on. An older guard just answers, and then the screen only has its usual sizes. NodeDesk notices that once and does not wait for it again for ten minutes. An older guard does not know the word and closes the connection. Turning the guard on also sets up the driver, and `screen.txt` beside the program is empty or says why that failed. Without that file the guard is an older one: where Windows approves without a question it is replaced anyway, and on other laptops the app asks once (`litAsked`). [More about it](virtual-screen.md).
- **New versions.** The guard stays when NodeDesk gets a new version. `version.txt` beside it says which language it speaks. Another one counts as turned off. Where Windows approves without a question, the app replaces it at its next start.
- **Not as safe as it could be yet.** While nobody is signed in, the part that talks to the network runs as the service, with all rights. It is the same code as in NodeDesk, and it lets nobody in who is not in the list. A later version should give it fewer rights. And an approval cannot prove that the program is ours, because it is not signed: a harmful program of the same person could put itself in its place shortly before.
- **What it costs.** Every program of this person can talk to the guard, because it cannot tell them from NodeDesk. Such a program could look at the lock screen and type there, but it still needs the password or PIN to get in. And whoever gets into the account of the person at Google can try that from far away.

## Contract: phone app

`dev.nodedesk.app.Core` is a Kotlin `object` with these native methods, implemented in `apps/android/core` as library `nodedesk`. Every method returns at once and may be called from any thread unless noted.

```kotlin
external fun start(                                                           // once, first, from Application.onCreate
    context: Context, folder: String, deviceName: String,
    machine: String,                                                          // stays the same when the app is installed again
    downloads: String?,                                                       // the folder for files from other devices. null before Android 11
    tokens: Tokens, shelf: Shelf, board: Board, google: String?)              // google: the address of a pretended Google in test versions
external fun listen(listener: Listener?)                                      // fun interface Listener { fun onEvent(json: String) }, called on other threads
external fun account(): String                                                // what the event account says, for the start
external fun signIn()                                                         // the person has allowed it, so Tokens has a token now
external fun signOut()
external fun look(yes: Boolean)                                               // the list can be seen at the moment
external fun refresh()                                                        // reads the list now and asks every PC again. An event account always follows
external fun rename(id: String, name: String)                                 // answers with the event changed. An empty name brings back the device's own
external fun remove(id: String)                                               // answers with the event changed
external fun cancelChange()                                                   // ends a rename or remove that has no answer yet
external fun connect(id: String, width: Int, height: Int, fps: Int, sound: Boolean)
    // opens this PC beside those that are open. Each has a connection of its own. One that is open already begins anew
external fun front(pc: String?)                                               // the person looks at this one now, or at none. Only this one is heard, hears the phone and has the same clipboard
external fun surface(pc: String, surface: Surface?)                           // every PC has a decoder and a surface of its own. null: returns only when the old one is no longer used
external fun send(pc: String, message: String)                                // a wire ToHost message as JSON
external fun sendFiles(pc: String, names: Array<String>, sizes: LongArray, files: IntArray) // open files as detached descriptors. The core closes them
external fun saveFiles(pc: String, offer: Int)                                // everything in this offer of the PC
external fun cancelFiles(pc: String, job: String)                             // send or save
external fun level(microphone: Boolean): Int                                  // how loud the phone's microphone was at most since the last time, or what the phone plays: 0 to 100
external fun microphone(pc: String, on: Boolean)                              // the PC hears this phone. The app decides when, and says it again for every link, also for one that came back. Only taken while the page is seen (pause)
external fun metered(on: Boolean)                                            // the network costs by the amount: silence is not sent. Counts until it is said again, also before start
external fun share(on: Boolean)                                              // pictures that are copied on the PC may come to Board now. Not at the beginning. Counts until it is said again
external fun copied(pc: String, png: ByteArray?)                              // a picture for the clipboard of the PC, answered with the event copied. null stops one that is still on its way
external fun disconnect(pc: String)
external fun networkChanged(other: Boolean)                                   // the default network of Android is another one now or came back. false: something about it is different
```

```kotlin
/** Called on a thread that may wait. */
fun interface Tokens {
    /**
     * A token for the account with this address, or for the one that was chosen last while the address is not known.
     * `refused` is a token that Google does not accept any more and that must not come again.
     * Returns "" if only the person can help, by signing in again, "-" if Google cannot be reached, and null if there
     * is none for another reason.
     */
    fun token(email: String?, refused: String?): String?
}
```

```kotlin
/** Puts files into Downloads. Called on threads that may wait. */
interface Shelf {
    /** Makes a new file and returns its address, or null if that does not work. Nobody else sees the file yet. */
    fun create(name: String, size: Long): String?
    /** A detached descriptor to write to, or -1. */
    fun open(address: String): Int
    /** The file is complete and can be seen now. Returns the name that it got, or null if that does not work. */
    fun finish(address: String): String?
    fun delete(address: String)
}
```

```kotlin
/** The clipboard of the phone, for pictures of the PC. Called on a thread that may wait. */
fun interface Board {
    /** Somebody has copied this picture on the PC, as PNG. Returns whether it can be pasted here now. */
    fun put(png: ByteArray): Boolean
}
```

`width` and `height` are the largest picture this phone can use. Pass the longer edge of the screen twice, so that zooming in stays sharp. The picture always has the shape of the PC's screen.

**Several PCs at the same time.** The app keeps up to four connections. It sends `pause` to a PC that goes behind, so no pictures and no sound come from there, and takes it back when the person returns: that needs no new connection. What is copied on a PC only comes to the phone while the person looks at it or has left it less than two seconds ago. The microphone goes off with every `front` and `connect`, and an order for it names its PC, so a voice never gets to another one. Without a surface pictures are answered but not shown.

Events are JSON objects with the field `e`. `link`, `message`, `files`, `copied`, `stats` and `waking` are about one of the open PCs and have its id in `pc`. A new listener first gets the last `link` of every one:

| Event | Fields |
| --- | --- |
| `account` | `state`: `out`, `opening`, `in`; `email` or null; `problem`: null, `noInternet`, `cancelled`, `ended`, `removed`, `unavailable` (this copy of NodeDesk cannot sign in), `full` (the account has no space left), `leaving` (signed out, but Google has not heard of it yet), `failed`; `name`: what the others call this device; `devices`: the others, last used first: `id`, `name`, `platform`, `used` (unix seconds or null), `here`: `yes`, `off`, `no`, or null if nothing was proven in the last 60 seconds, also because this device has no internet connection; `last`: null or the last proven answer, `here` with `at` (unix seconds); `seen`: null or when the PC could be reached last (unix seconds). For phones these three are null. `asking`: the list was opened or refreshed just now and not all PCs have answered yet, see [below](#what-the-pcs-answered-last). Comes after `listen`, after every change, after `refresh`, and when an attempt to sign in ends, also if everything is as it was before |
| `changed` | the answer to `rename` and `remove`: `id`, `problem`: null, or one of those above. The app has sentences for `noInternet` and `full`, everything else is `failed`. `cancelled` answers a change that `cancelChange` ended: what Google has not heard by then does not happen. If it has, the list shows it soon |
| `link` | `state`: `connecting`, `connected`, `reconnecting`, `ended`; for `ended` also `why`: `closed`, `unreachable`, `noInternet`, `removed`, `oldVersion`, `off`, `replaced`, `endedThere` |
| `message` | `message`: a wire `ToViewer` message: `welcome`, `picture`, `displays`, `screen`, `cursor`, `cursorShape`, `clipboard`, `share`, `files`, `admin`, `helper`, `helperLine`, `microphone`, `field` |
| `files` | what happens with files, several times a second while they move: `job`: `send` or `save`; `state`: `moving`, `done`, `failed`; `name` of the present file, or of the one that failed; `nth` of `count`; `bytes` of `size`, both for all files together; for `failed` also `why`: `cancelled`, `full`, `gone`, `changed`, `lost`, `failed` |
| `copied` | the answer to `copied`: `there` says whether the PC can paste the picture now. Nothing comes about one that something newer took the place of |
| `stats` | once a second: `fps`, `ms` (time to the PC and back), `direct`, `kbps`; since 2.9.0 also `detour`, when there is still no direct way after ten seconds: `vpnHere`, `vpnThere` or `other` |

### What the PCs answered last

`crates/viewer` keeps the last answer of each PC in `seen.json`, next to the list of devices, so the first `account` after a start already says something about every PC.

- **Only what is proven.** `yes`, `off` and a session count at once, also a session that the PC ends with `off`. A `no` counts only when the second question had no answer either, so `here` can be `no` for some seconds while `last` still says something else or nothing. Nothing is kept while this device has no internet connection, or when the PC does not know this device.
- **Whose it is.** The file belongs to one account and is emptied when this device leaves it. A device that is removed goes from the file too. A damaged file is an empty one, and a time in the future counts as now.
- **The times** go on with every answer, but no event comes only for that. The next event with a real change has the newest ones, also when `here` becomes null.
- **`asking`** is true after the list was opened and after `refresh`, until every PC has answered, and never for more than 13 seconds. `removed` is an answer. A first `no` is not, because it is checked. The questions every 30 seconds are silent. `refresh` does not end questions that are on their way.

A connection that was lost is tried again for 60 seconds. The last picture stays on the surface. `ack` and `needKey` are sent by the core, everything else by the app, also `helper`. `again`, `quality`, `display` and `paused` in `hello` and `at` in `input` are filled in by `crates/viewer`, the three in the middle from the messages that the app has sent since `connect`. So the app sends its wishes right after `connect` and does not wait for `welcome`. What it changes after `hello` and before `welcome` the core sends after `welcome`. The exact JSON of all messages is in `crates/wire/src/lib.rs`: tag `t` for messages, `k` for input, camelCase names. `crates/wire/tests/messages.json` has an example of every message and every event, and tests read it. A new message or field gets a new line there, and no line is ever deleted, because the old ones prove that older versions still fit.

## Contract: PC window

Tauri commands, all async. Errors are finished sentences for the person.

```ts
type Remote = {
  name: string                                             // what the others call this PC
  access: boolean; online: boolean
  account: {
    state: 'out' | 'opening' | 'in'; email: string | null
    problem: null | 'noInternet' | 'cancelled' | 'ended' | 'removed' | 'unavailable' | 'full' | 'leaving' | 'failed'
  }
  devices: {                                               // the other devices of the account, last used first
    id: string; name: string; platform: 'windows' | 'android'; used: number | null
    here: 'yes' | 'off' | 'no' | null                      // only for PCs. These three and asking are as in the event account of the phone
    last: { here: 'yes' | 'off' | 'no'; at: number } | null
    seen: number | null
  }[]
  asking: boolean
  connected: string[]                                      // the ids of the devices that control this PC now, in the order in which they came
  microphone: string | null                                // the programs here hear the microphone of this one of them
  keepAwake: boolean; startWithWindows: boolean
  lidSleeps: boolean                                       // plugged in, closing the lid still puts this PC to sleep
}
remote_status(): Remote                                    // also sent as the event "remote-changed" with a Remote
remote_looking({ yes })                                    // the list can be seen at the moment
account_sign_in()                                          // opens the page of Google in the browser. While it is open: shows it again
account_cancel()                                           // stops waiting for the browser: `out` without a problem
account_sign_out()
device_rename({ id, name })                                // an empty name brings back the device's own
device_remove({ id })
device_cancel()                                            // ends a rename or remove that has no answer yet
remote_access({ on })                                      // allow connections to this PC
remote_browsers({ on })                                    // allow control from a browser
remote_end({ device: string | null })                      // end the connection of this device to this PC, or of all
remote_settings({ keepAwake, startWithWindows })
remote_lid()                                               // keep working with the lid closed while plugged in
computer_connect({ tab, id, width, height, fps, sound, events, media })   // events: Channel<the same JSON events link, message, stats and files as on the phone>, media: Channel<ArrayBuffer>
computer_front({ tab })                                    // the person looks at this tab now, or at none that shows a PC: 0
computer_send({ tab, message })                            // a wire ToHost message as an object. The window sends { tab, message } as a message of the browser part instead, which is quicker and has no answer
computer_shown({ tab, id })                                // the picture with this id is on the screen, or was dropped. The same way: { tab, shown: id }
computer_pick({ tab })                                     // asks for files in a window of Windows and sends them
computer_give({ tab, paths })                              // sends files that were dropped on the picture. The error says it if there is a folder among them
computer_save({ tab, offer })                              // saves everything in this offer in the Downloads folder
computer_stop({ tab, job })                                // 'send' or 'save'
computer_picture(png, { tab, at }): string                 // saves a picture of the other screen in the Downloads folder. The picture is the body, tab and the time for the name are headers. Returns the name of the file
computer_disconnect({ tab })
window_about(): Handed | null                              // since 2.19.0: the PC that this window belongs to. null: this is the window with the tabs
computer_window({ id, name })                              // opens a window for this PC, or brings the one that it has to the front
computers_apart(): string[]                                // the ids of the PCs that have a window. Also sent as the event "computers-apart"
computer_out({ tab }): boolean                             // this tab becomes a window. First the event `out` comes, and the page answers with computer_hand
computer_hand({ tab, known, pulled })                      // lets go of the connection without ending it. known: what the next page has to know, pulled: the person pulled the tab out
computer_take({ tab, events, media }): boolean             // the next page goes on with it. The first event is `in`, with what computer_hand said. false: it is gone, so connect
computers_back(): Handed[]                                 // the PCs that become tabs now. The event "computers-back" says that there are some
window_home()                                              // shows the window with the start page
window_go({ id, name })                                    // to this PC, in its window or its tab, else the window with the tabs opens it
window_step({ by })                                        // to the next PC (1) or the one before (-1). The window with the tabs gets it as the event "window-step"
type Handed = { tab: number; id: string; name: string; handed: boolean }   // handed: its connection is there already
report_save({ at }): string                                // saves the log with the versions of NodeDesk and Windows in the folder for received files, and shows it there. Nothing leaves this PC. Returns the name of the file
files_hint(): boolean                                      // whether to say that files can be dropped. True only the first time
type Helper = { on: boolean; key: boolean; model: string; models: { id: string; name: string }[] }   // of this PC. The key itself never gets to the window
helper_status(): Helper
helper_start({ key, model })                               // asks the AI service of this model whether the key works, keeps it and turns the helper on
helper_settings({ on, model })                             // with the key that is there
helper_forget({ maker })                                   // deletes the key for this service, and turns the helper off if it worked with it
admin_all({ both }): void                                  // after `admin_first`: the lock screen, and with `both` this too, with one approval
admin_status(): boolean                                    // whether devices reach programs that run as administrator
admin_first(): boolean | null                              // not null, only once: nobody has decided yet and Windows would ask now. False: only about the lock screen
guard_status(): boolean                                    // whether devices reach the lock screen of this PC
guard_change({ on })                                       // Windows asks the person at this PC first. Counts from the next connection on
admin_change({ on })                                       // Windows asks the person at this PC first. Counts from the next connection on
type Update = { state: 'none' | 'ready' | 'installing' | 'failed'; version: string }   // a newer version, see docs/adr/0004
update_status(): Update                                    // also sent as the event "update-changed" with an Update
update_look(): Update                                      // looks for a newer version now and fetches it, without waiting for the next look
update_install()                                           // closes NodeDesk, so it only answers if it did not work
```

```ts
computer_speak({ tab, rate })                              // that PC hears the microphone here, with so many samples per second. null: not any more
computer_words(samples)                                    // the body is samples of 16 bits, and tab is a header. Answers whether somebody still hears them
computer_board({ tab }): Board | null                      // what is on the shared clipboard. The event { e: 'board' } says that it changed
type Board = { here: boolean } & (                         // here: copied on this PC
  | { kind: 'text'; text: string; more: boolean } | { kind: 'picture'; png: string | null }
  | { kind: 'files'; names: string[]; count: number } | { kind: 'long' | 'kept' })
```

**Tabs.** Several PCs are open at once. The window gives each one a number that never comes again, `tab`, and says with every command which one is meant. Behind each tab is a `Viewer` of its own, made with `Viewer::another`: they share the link, the account and what is known about the PCs, and only the first one reports `account`. The window says with `computer_front` which tab is in front, and only that one shares the clipboard. What was copied on a PC may arrive up to 2 seconds after its tab was left. The window itself sends `pause` to every PC that is not in front, so those stay connected and send neither pictures nor sound. Signing out closes them all.

For files through [the second door](#the-second-door). `computer_pick` and `computer_give` stay for older PCs. The window gets names and numbers, never a path.

```ts
type Why = 'cancelled' | 'full' | 'gone' | 'changed' | 'inUse' | 'denied' | 'long' | 'many' | 'folders' | 'anew' | 'failed'
type Post = {
  jobs: {
    id: string; out: boolean                               // out: this device sends
    with: { id: string; name: string; phone?: boolean }    // phone: true if it is one, otherwise it is missing
    state: 'waiting' | 'looking' | 'checking' | 'moving' | 'reading'   // reading: bytes is what was read again
    why: null | 'away' | 'noInternet' | 'off' | 'older' | 'far' | 'paused'   // why it waits. null: another one is before it
    name: string | null                                    // of the one file or folder. null: several
    files: number; nth: number                             // without folders
    bytes: number; size: number
    left: number | null                                    // seconds. null for the first 3 and while nothing moves
    direct: boolean | null
  }[]
  past: {                                                  // the newest first, 30 at most
    id: string; out: boolean; with: { id: string; name: string; phone?: boolean }
    at: number                                             // unix seconds
    state: 'done' | 'failed' | 'cancelled'
    why: null | Why | 'removed' | 'late' | 'closed'        // for cancelled: null if it was done here, 'cancelled' if on the other side
    name: string | null; files: number; size: number
    failed: number; first: { name: string; why: Why } | null   // so many files failed, and the first of them
    same: number                                           // so many files were read again there and are the same
    left: number                                           // so many links were left out
    again: boolean; open: boolean                          // there is a button "Try again", "Open folder"
  }[]
  older: string[]                                          // ids of PCs whose NodeDesk has no second door
}
files_status(): Post                                       // also sent as the event "files-changed", at most 5 times a second
files_pick({ to, folder })                                 // asks for files or for folders in a window of Windows and sends them
files_send({ to, paths })                                  // sends what was dropped
files_cancel({ id })
files_again({ id })
files_pause({ id, on })                                    // only what goes out
files_anyway({ id })                                       // also without a direct way
files_clear()                                              // empties the list of what is over, deletes no received file
files_open({ id })                                         // opens the folder and marks what arrived. id null: opens Downloads
folders_list({ device, path }): Folder                     // what is in a folder of that PC. device null: of this one. An empty path: where one can begin
folders_get({ device, path, names })                       // that PC sends these things to this one
folders_send({ to, path, names })                          // this PC sends them to that one
files_quit()                                               // the answer "Quit" to the question that the event "files-quit" asks for
```

Who used this PC, since 2.0.0-preview.17. It is in `visits.json` and never leaves the PC. A device that comes back within a minute goes on with its line. Signing out deletes it.

```ts
type Visit = { id: string; name: string; from: number; until: number | null; here: boolean }   // unix seconds. until null: it is here, or nobody knows
visits_status(): Visit[]                                   // the newest first, 100 at most. Also sent as the event "visits-changed"
visits_clear()                                             // those that are here stay
```

What somebody chose on this PC. It is in `settings.json`, beside what the native half needs for itself.

```ts
type Choices = {
  folder: string | null                                    // the name of the folder for received files. null: Downloads
  tell: boolean                                            // Windows says when files arrive
  lidRead: boolean                                         // somebody closed the line about the lid
  quality: 'auto' | 'saver' | 'sharp'                      // of every PC, chosen only in the settings since 2.1.2
  sound: boolean                                           // of every PC that is not in pcs
  keys: boolean                                            // the Windows key and Alt+Tab go to the other PC in full screen
  touchpad: boolean                                        // fingers on this screen move the pointer. false: they press what is under them
  menu: boolean                                            // the menu of files and folders in Windows has an entry for sending them
  clipboard: boolean                                       // shared with devices that are connected and with the PC in front. See "The shared clipboard"
  pcs: { [id: string]: { quality: 'auto' | 'saver' | 'sharp'; sound: boolean; silent?: true } }   // of each PC for which somebody chose something. Its quality is from older versions and does not count
  together: boolean | null                                 // the same settings as the other PCs. null: signed out. Since 2.16.0
  mine: { name: string; keys: number[] }[]                 // the shortcuts that the person made on a phone
  windows: boolean                                         // each PC opens in a window of its own. Since 2.19.0
  jumps: { [to: string]: string }                          // keys for going to another PC, such as Ctrl+Alt+1, where they are not as at first. to: next, previous or the id of a PC. '': no keys
}
choices_status(): Choices                                  // also sent as the event "choices-changed" with a Choices
choices_change({ patch })                                  // everything but the folder, and of pcs and jumps only those that are different now. null for one of jumps: as at first
choices_together({ on })                                   // sent again as "choices-changed"
choices_folder()                                           // asks for another folder in a window of Windows. Counts for the next files
```

On the phone the same `Post` comes as the event `post`, with these functions beside those above:

```kotlin
external fun giveFiles(to: String, names: Array<String>, sizes: LongArray, files: IntArray)   // open files that nobody here uses any more. The engine closes them. The PC does not have to be shown
external fun cancelGiving(id: String)
external fun giveAgain(id: String)
external fun clearFiles()
```

`media` carries one record per message. In the window a record comes in memory that both halves share, as the event `sharedbufferreceived` with `{ media: <the number of the channel> }`, and through the channel only where Windows is too old for that. Byte 0 is 1 for a picture, 2 for sound, 3 for a sound format and 4 for "start over, a key picture follows". A picture continues with its wire record (4 bytes id, 1 byte key, 8 bytes time, then H.264 in Annex B form), a sound packet with its own (8 bytes time, then AAC), a sound format with JSON.

## What people see

Both apps use these sentences, so that phone and PC say the same. `{pc}` is the name of the PC. The phone says "this phone", the PC app "this PC".

| When | Sentence |
| --- | --- |
| signed out | Sign in with the same Google account on all your devices. They find each other by themselves. |
| the button | Sign in with Google |
| `opening`, PC | Continue in your browser. Choose your Google account there. |
| `opening`, phone | Signing in… |
| `problem: noInternet` | This phone has no internet connection. |
| `problem: cancelled` | You are not signed in yet. |
| `problem: ended` | Google asks you to sign in again. |
| `problem: removed` | This phone was removed from your devices. Sign in to add it again. |
| `problem: unavailable` | This copy of NodeDesk cannot sign in. Install the newest one. |
| `problem: noServices`, phone | The services of Google are missing on this phone or too old. NodeDesk needs them to sign in. |
| `problem: full` | Your Google account has no space left. Free some up there and try again. |
| `problem: leaving` | You are signed out. This phone stays in your list of devices until it has internet again. |
| `problem: failed` | Signing in did not work. Try again in a moment. |
| `changed: failed` | That did not work. Try again in a moment. |
| `here: yes` | Online |
| `here: off` | Connections are turned off there |
| `here: no` | Offline |
| `here: no, seen before` | Offline · last online {time} |
| `here: null, seen before` | Last online {time} |
| `here: null, never seen` | Checking… |
| no other device | PC: No other devices yet. Install NodeDesk on your phone or on another PC and sign in there with the same account. Phone: No PC yet. Install NodeDesk on your PC and sign in there with the same account. |
| before removing | Remove {name}? NodeDesk is signed out there. {name} cannot connect until somebody signs in there again. |
| a new device, message of Windows | {name} was added to your devices. It can control this PC now. If this was not you, remove it in NodeDesk and secure your Google account. |
| `connecting` | Connecting to {pc}… |
| `waking` | {pc} seems to be asleep. Waking it up, which can take a minute… |
| `reconnecting` | The connection was lost. Trying again… |
| `ended: closed` | (nothing, back to the list) |
| `ended: unreachable` | {pc} does not answer. Check that it is on, connected to the internet and that NodeDesk is open there. |
| `ended: unreachable, after waking` | {pc} does not answer, and NodeDesk could not wake it up. Somebody has to turn it on there. |
| `ended: noInternet` | This phone has no internet connection. |
| `ended: removed` | {pc} does not know this phone. Check that both are signed in with the same Google account. |
| `ended: oldVersion` | NodeDesk is older on one of the two devices. Update it on both. |
| `ended: off` | Connections are turned off on {pc}. Turn them on in NodeDesk there. |
| `ended: replaced` | Another device is connected to {pc} now. |
| `ended: endedThere` | The connection was ended on {pc}. |
| `screen: locked` | {pc} is locked or Windows asks for permission. Only someone at the PC can continue here. You can change that in NodeDesk on the PC, under Settings. |
| `screen: off` | {pc} has no screen to show right now. If it is a laptop with a closed lid, open the lid or connect a monitor. Trying again… |
| `admin` | Windows does not let NodeDesk click or type in this window, because its program runs as administrator. You can change that in NodeDesk on the PC, under Settings. |
| `admin: all` | Windows does not let NodeDesk click or type while a program that runs as administrator is in front. Someone at the PC has to close it. |
| `fit: the switch`, phone | Fit to this phone. The screen of the PC takes a shape and a size of text that suit your phone while you are connected. |
| `fit: another device has it`, phone | The screen of the PC already fits another device. |
| `fit: not possible`, phone | The PC cannot change its screen right now. |
| `share: off` | PC: {pc} does not share its clipboard. You can change that in NodeDesk on the PC, under Settings. Phone: This PC does not share its clipboard. You can change that in NodeDesk on the PC, under Settings. |
| the shared clipboard, in the settings | PC: Share the clipboard. Text and pictures that you copy can be pasted on the other device while it is connected, and files on another PC. What a password manager copies always stays where it is. Phone: Share the clipboard. Text and pictures that you copy on the PC can be pasted on this phone, and the other way round. |
| `paste: nothing is copied`, phone | There is no copied text or picture on this phone. |
| `paste: turned off on the phone`, phone | The shared clipboard is turned off on this phone. You can turn it on under Settings. |
| `paste: a picture`, phone | Sending the picture to the PC… |
| `paste: a picture, and the person has gone on`, phone | The picture is on the PC now. Tap Paste again where you want it. |
| `paste: a picture that did not arrive`, phone | The picture did not get to the PC. Try again. |
| `paste: a picture for an older PC`, phone | This PC only takes copied text at the moment. For pictures it needs the newest NodeDesk. |
| `microphone: before Android asks`, phone | Programs on {pc} can hear this phone, like the microphone of a laptop. With the buttons Continue and Not now |
| `microphone: on`, phone | Microphone on. Programs on the PC hear this phone now. With the button Turn off |
| `microphone: off`, phone | Microphone off. It stays off until you turn it on again. |
| `microphone: failed`, phone | The microphone does not work at the moment. Try again. |
| `microphone: not allowed`, phone | NodeDesk may not use the microphone. You can allow it in the settings of Android, under Apps. |
| `sound: older PC`, PC | NodeDesk on {pc} is older. Update it there to see and choose its devices. |
| `microphone: PCs opened`, PC | Use my microphone on PCs I open. Programs there hear you, as if you sat in front of them. You can turn it off for one PC in its sound panel. |
| `sound: no virtual microphone`, PC | Programs on {pc} cannot hear you. |
| `cable: possible`, PC | Programs on {pc} cannot hear you yet. NodeDesk can set that up now. |
| `cable: working`, PC | Setting up the microphone. If Windows asks on {pc}, somebody there has to choose Yes. |
| `cable: restart`, PC | The microphone is there after the next restart of {pc}. |
| `cable: refused`, PC | Nobody chose Yes on {pc}, so nothing has changed. |
| `cable: failed`, PC | The microphone could not be set up on {pc}. |
| `sound: the microphone is on`, PC | Programs on {pc} hear your microphone now. |
| `sound: the microphone went off`, PC | {pc} does not hear your microphone any more. Turn it on again under Sound. |
| `sound: not allowed`, PC | Windows does not let NodeDesk use the microphone. Allow it in the Windows settings, under Privacy & security. |
| `clipboard: nothing yet`, PC | Copy something on one of the two PCs. Text, pictures and files can be pasted on the other one. |
| `clipboard: too long`, PC | This text is too long, so it cannot be pasted on {pc}. |
| `clipboard: private`, PC | What you copied last stays on this PC. It is a password or something that NodeDesk does not know. |
| `microphone: missing on the PC`, phone | This PC cannot hear your phone. |
| `microphone: the PC can get one`, phone | This PC cannot hear your phone yet. |
| `speak: before it listens`, phone | One moment… |
| `speak: nothing said yet`, phone | Tap where the text should go on {pc}, then speak. |
| `speak: forgotten`, phone | Nobody has spoken for 10 minutes, so the phone has stopped listening. |
| `speak: no internet`, phone | Your phone needs the internet to turn speech into text. Try again. |
| `speak: failed`, phone | Your phone cannot turn speech into text at the moment. Try again. |
| `speak: not allowed`, phone | The part of your phone that turns speech into text may not use the microphone. You can allow it in the settings of Android, under Apps. |
| `speak: missing on the phone`, phone | This phone cannot turn speech into text. |
| `sound check: none`, phone | Programs on {pc} cannot hear you. With Speak to type, the phone types there what you say. |
| `sound check: possible`, phone | Programs on {pc} cannot hear you yet. NodeDesk can set that up now. |
| `sound check: working`, phone | Setting up the microphone. If Windows asks on {pc}, somebody there has to choose Yes. |
| `sound check: restart`, phone | The microphone is there after the next restart of {pc}. |
| `sound check: refused`, phone | Nobody chose Yes on {pc}, so nothing has changed. |
| `sound check: failed`, phone | The microphone could not be set up on {pc}. With Speak to type, what you say is typed there. |
| `sound check: off`, phone | The microphone of your phone is off. |
| `sound check: older`, phone | NodeDesk on {pc} is older. Update it there to see whether your voice arrives. |
| `sound check: speak`, phone | Say something. Both bars should move. |
| `sound check: arrives`, phone | {pc} hears you. |
| `sound check: lost`, phone | {pc} does not hear you, although your phone does. Turn the microphone off and on again, or use Speak to type. |
| the microphone of a device is on, message of Windows, once in a visit | The microphone of {name} is on. Programs on this PC hear it in place of the PC's own microphone. |
| `helper: off` | The helper is turned off on {pc}. Turn it on in NodeDesk there, under Settings. |
| `helper: ready` | Say what you want done on {pc}. An AI does it while you watch. It can make mistakes: stop it at any time, or use {pc} yourself and it pauses. While it works, pictures of the whole screen go to the AI service. |
| `helper: working` | Working… |
| `helper: paused` | Paused, so that you can use {pc} yourself. |
| an offer of files | {name}, {size}. For several: {count} files, {size}. With the buttons Save and Dismiss |
| connections are off, card of this PC, PC | Connections are turned off. No device can connect to this PC or send files to it. |
| where received files are, PC | Files you receive are in Downloads. With the button Open folder |
| the folder does not open, PC | The Downloads folder could not be opened. |
| the window for another folder, PC | Save received files in |
| NodeDesk may not write in it, PC | NodeDesk may not save files in {folder}. Choose another folder. |
| a choice is not kept, PC | This could not be saved. |
| somebody chose another folder, PC | Its name stands wherever these sentences say Downloads and mean this PC. |
| the first picture of a PC that takes files, once, PC | You can drop files here to send them. |
| files held over the picture, PC | Let go to send the files to {pc}. |
| a folder in it | Folders do not work yet. Pack them into a zip file first. |
| more than 500 | Only the first 500 files. |
| `files: moving` | Sending {name}… or Saving {name}… For several: Sending file {nth} of {count}… |
| `files: done` | {name} is in the Downloads folder of {pc}. or {name} is in your Downloads folder. For several: {count} files are in … |
| `files: cancelled` | (nothing) |
| `files: full` | {pc} has no space left for {name}. or There is no space left for {name}. |
| `files: gone` | {name} is not there any more. |
| `files: changed` | {name} changed in the meantime. Try it again. |
| `files: lost` | The connection was lost before {name} was complete. |
| `files: failed` | {name} could not be sent. or {name} could not be saved. |
| files arrived, message of Windows | {name} from {device}. It is in your Downloads folder. For several: {count} files from {device}. They are in your Downloads folder. |

**When a PC was there.** {time} is "just now" for less than a minute, then "a minute ago" or "5 minutes ago", "an hour ago" or "3 hours ago" on the same day, "yesterday", and otherwise the date: "on 3 September", with the year if it is another one. `here` counts also while Google cannot be reached: a PC that answers proves that there is a network. What a PC said before never looks like what it says now: the colour is quiet, and there is a ring in place of the full dot. The dot breathes softly only while `asking` is true and `here` is null. Without internet and without anything known, the phone says nothing about the PC, and the PC app says when it was used last, as it does for phones.

### Files through the second door

These sentences are for [the second door](#the-second-door). They have a table of their own, because the tests of the phone compare the first one with what the phone says today. `{what}` is the name of the one file or folder, otherwise "12 files". `{device}` is the name on the person's list. On the phone "this PC" is "this phone".

Buttons: Send files · Choose files · Choose a folder · Open folder · Open Downloads · Try again · Clear · Cancel · Pause · Go on · Send anyway · Dismiss · Show all · Done · Quit · Keep running

| When | Sentence |
| --- | --- |
| `post: choose`, the title | Send to {pc} |
| `post: choose`, on the start page | Choose files or a whole folder. You can also drop them on the name of a device. |
| `post: choose`, for a phone | Open NodeDesk on the phone. The files go as soon as it is open. |
| `post: choose`, beside the picture | Choose files or a whole folder. You can also drop them on the picture. |
| `post: choose`, how to get a file, beside the picture | To get a file from {pc}, copy it there. NodeDesk then offers to save it here. |
| `post: choose`, title of the window of Windows | Send files to {pc} or Send folders to {pc} |
| `post: held`, over the window, on each PC | Send to {pc} |
| `post: held`, over a PC, on it | Let go to send |
| `post: held`, over a PC, or beside with one PC | Let go to send the files to {pc}. |
| `post: held`, beside, with several PCs | Let go and choose a device. |
| `post: held`, below it | They land in the Downloads folder there. |
| `post: dropped`, with several PCs | Send to which device? |
| `post: dropped`, no PC is there | None of your PCs is there at the moment. |
| `post: grey, no` | {pc} is not there at the moment. |
| `post: grey, off` | Connections are turned off on {pc}. Turn them on in NodeDesk there. |
| `post: grey, older` | NodeDesk on {pc} is older. It updates itself. |
| `post: busy` | Too many files are waiting for {pc} already. Try again when some of them are there. |
| `post: looking` | Looking through the files for {pc}… |
| `post: checking` | Checking what {pc} has already… |
| `post: waiting`, another one is before it | Next: {what} to {pc} |
| `post: waiting, away` | Waiting for {pc}. It goes on by itself. |
| `post: waiting, away`, for a phone | Open NodeDesk on {pc}, and then it goes on. |
| `post: waiting, noInternet` | This PC has no internet connection. It goes on by itself. |
| `post: waiting, off` | Connections are turned off on {pc}. It goes on when they are on again. |
| `post: waiting, off`, for a phone | {pc} cannot take files. It needs Android 11 or newer. |
| `post: waiting, older` | NodeDesk on {pc} is older. It updates itself, and then it goes on. |
| `post: waiting, older`, for a phone | NodeDesk on {pc} is older. Update it there, and then it goes on. |
| `post: waiting, far` | Waiting for a direct way to {pc}. Every other way is slow. |
| `post: paused` | Paused: {what} to {pc} |
| `post: reading` | Everything is there. {pc} reads it again to be sure. or Everything is here. This PC reads it again to be sure. |
| `post: moving` | {what} to {pc}, {time} or {what} from {device}, {time} |
| `post: moving`, several | {nth} of {count} files to {pc}, {time} or {nth} of {count} files from {device}, {time} |
| `post: time` | less than a minute left, a minute left, {n} minutes left, an hour left, {n} hours left, more than a day left |
| `post: how much` | {bytes} of {size} |
| `post: more than three` | and {count} more |
| `post: no direct way` | This can take longer, there is no direct way between the devices. |
| `post: moving`, phone | You can leave NodeDesk. It goes on. If Android does not allow that: Keep NodeDesk open until it is done. |
| `post: on the card of the PC` | Online · sending {nth} of {count} files or Online · receiving {nth} of {count} files |
| `post: sent`, just now | They are in the Downloads folder there. For one: It is in the Downloads folder there. |
| `post: received`, just now | They are in your Downloads folder. For one: It is in your Downloads folder. |
| `post: list` | {what} to {pc} or {what} from {device} |
| `post: list, sent` | In Downloads on {pc}, {time} |
| `post: list, received` | In Downloads, {time} |
| `post: read again` | Read again, everything is the same. If somebody moved some of them already: {count} of {files} read again, all the same. |
| `post: list, checked` | checked |
| `post: list, empty` | Files you receive are in Downloads. |
| `post: list, some failed` | {count} of {files} files were not sent. or {count} of {files} files did not arrive. Then the sentence of the first one |
| `post: list, cancelled` | Cancelled, {time} |
| `post: list, cancelled there` | Cancelled on {pc}, {time} |
| `post: links` | {count} links to other folders were left out. For one: A link to another folder was left out. |
| `post: did not get there` | {what} did not get to {pc} |
| `post: full` | {pc} does not have enough free space. or This PC does not have enough free space. |
| `post: gone` | {name} is not there any more. |
| `post: changed` | {name} was changed while it was on its way. Try it again. |
| `post: inUse` | {name} is open in another program. Close it there and try again. |
| `post: denied` | NodeDesk has no access to {name}. |
| `post: long` | The name {name} is too long, or it lies in too many folders. |
| `post: many` | These are too many files at once. Send the folders one by one, or pack them into a zip file. |
| `post: folders` | Folders cannot go to {pc} yet. |
| `post: failed` | {name} could not be sent. or {name} could not be saved. |
| `post: removed` | {pc} does not know this PC. Check that both are signed in with the same Google account. |
| `post: late` | {pc} was not there for 7 days. |
| `post: closed`, phone | NodeDesk was closed before {name} was sent. Choose it again. |
| `post: share`, phone: another app shares a file | Send to, and then the PCs |
| `post: share, only text`, phone | NodeDesk sends files. To send text, copy it and paste it on the PC. |
| `post: share, nothing to open`, phone | None of these files can be opened. |
| `post: nothing to open` | It is not in Downloads any more. |
| `post: some missing`, message of Windows | {count} files from {device}. They are in your Downloads folder. {failed} did not arrive. |
| `post: sent`, message of Windows while the window is closed | {what} to {pc}. It is in the Downloads folder there. For several: They are in the Downloads folder there. |
| `marked: the button` | Get files. What is marked there comes to this PC. |
| `marked: nothing` | No file is marked on {pc}. Click one there, in a folder or on the desktop, then choose Get files again. |
| `marked: locked` | {pc} is locked. Unlock it there to get files. |
| `marked: older` | NodeDesk on {pc} is older. It updates itself, and then this works. |
| `marked: failed` | {pc} could not send the files. Try it again. |
| `sides: the button` | Folders of {pc} |
| `sides: line at the top` | Choose files or folders on one side and copy them to the other. Nothing gets deleted. |
| `sides: nothing in it` | This folder is empty. |
| `sides: more` | Only the first 5,000 are shown. |
| `sides: this PC is closed` | Connections to this PC are off, so nothing can come in. Turn them on in the settings. |
| `sides: choice, one file` | 1 file, 48 KB |
| `sides: choice, files and time` | 12 files, 3.4 GB, about 6 minutes |
| `sides: choice, folder` | 1 folder and 3 files |
| `sides: choice, time` | less than a minute, about a minute, about 6 minutes, about an hour, about 2 hours |
| `sides: choice, cable` | A cable would be faster. |
| `sides: locked` | {pc} is locked. Unlock it there to see its folders. |
| `sides: gone` | This folder is not there any more. |
| `sides: denied` | NodeDesk has no access to this folder. |
| `sides: older` | NodeDesk on {pc} is older. It updates itself, and then you see its folders here. |
| `sides: off` | Connections are turned off on {pc}. Turn them on in NodeDesk there. |
| `sides: away` | {pc} does not answer. Check that it is on and has internet. |
| `sides: no internet` | This PC has no internet connection. |
| `sides: removed` | {pc} does not know this PC. Check that both are signed in with the same Google account. |
| `sides: failed` | The folder could not be read. Try it again. |
| `post: quit` | Quit NodeDesk? Files are still on their way. They go on when NodeDesk is open again. |
| `post: update by hand` | Files are on their way at the moment. Try again when they are done. |

### New versions of the phone app

Only the phone says these, see [how the phone updates itself](adr/0005-phone-updates.md). The PC app updates itself without a question. `{version}` is the newer version, `{size}` the size of its file. A card has a title, one or more sentences and buttons.

| When | Sentence |
| --- | --- |
| `news: there` | There is a new version. NodeDesk {version}, {size} NodeDesk closes while Android installs it. Then open it again. You stay signed in. [Update] [Later] |
| `news: there, the network costs` | There is a new version. NodeDesk {version}, {size} Your network may cost money now. The new version needs {size}. NodeDesk closes while Android installs it. Then open it again. You stay signed in. [Update] [Later] |
| `news: there, not allowed yet` | There is a new version. NodeDesk {version}, {size} Android does not let NodeDesk install new versions yet. NodeDesk closes while Android installs it. Then open it again. You stay signed in. [Allow it] [Later] |
| `news: before Android asks` | Let NodeDesk update itself. Android first wants your permission for this. On the next page, allow it for NodeDesk and come back. If NodeDesk closes, open it again and tap Update. NodeDesk only installs its own new versions. [Open the page] [Not now] |
| `news: loading` | Loading the new version. {bytes} of {size} [Cancel] |
| `news: checking` | Loading the new version. Checking the file… [Cancel] |
| `news: waits, pc` | Loading the new version. Waiting until you leave the PC. [Cancel] |
| `news: waits, net` | Loading the new version. No internet at the moment. It goes on by itself. [Cancel] |
| `news: ready` | NodeDesk {version} is loaded. NodeDesk closes while Android installs it. Then open it again. You stay signed in. [Install] [Later] |
| `news: installing` | NodeDesk {version} is loaded. Android installs it now. NodeDesk closes for that. |
| `news: installing, no answer` | NodeDesk {version} is loaded. Android installs it now. NodeDesk closes for that. [Install] |
| `news: noInternet` | NodeDesk was not updated. This phone has no internet connection. [Try again] [Dismiss] |
| `news: noRoom` | NodeDesk was not updated. There is not enough space on this phone. NodeDesk needs {size} for a moment. [Try again] [Dismiss] |
| `news: gone` | NodeDesk was not updated. This version is not offered any more. [Dismiss] |
| `news: wrong` | NodeDesk was not updated. The file was damaged on the way, so NodeDesk deleted it. [Try again] [Dismiss] |
| `news: android` | NodeDesk was not updated. Android could not install the new version. [Try again] [Get it from the website] [Dismiss] |
| `news: blocked` | NodeDesk was not updated. This phone does not allow the new version. NodeDesk goes on working as it is. [Get it from the website] [Dismiss] |
| `news: otherCopy` | NodeDesk was not updated. This copy of NodeDesk cannot be updated. Remove it and install the one from the website. Then sign in again. [Get it from the website] [Dismiss] |
| `news: unfit` | NodeDesk was not updated. The new version does not work on this phone. [Dismiss] |
| `news: failed` | NodeDesk was not updated. That did not work. Try again in a moment. [Try again] [Dismiss] |
| `news: failed three times` | NodeDesk was not updated. The new version could not be installed. Get it from the website. [Get it from the website] [Dismiss] |
| `news: settings` | New versions |
| `news: settings, there` | Version {version} is available |
| `news: settings, looking` | Looking… |
| `news: settings, newest` | You have the newest version. |
| `news: settings, newer Android` | There is a newer version, but it needs a newer Android. |
| `news: settings, not looked` | NodeDesk has not looked yet. |
| `news: settings, turned off` | NodeDesk does not look by itself. |
| `news: settings, noInternet` | This phone has no internet connection. |
| `news: settings, failed` | That did not work. Try again in a moment. |
| `news: settings, a PC is open` | Leave the PC first. Then NodeDesk can update itself. |
| `news: settings, switch` | Look for new versions. When you open NodeDesk. It asks GitHub, where NodeDesk is published. Nothing is loaded before you say so. |
| `news: settings, button` | Look now |
| `news: the dot, for a screen reader` | Settings. There is a new version. |
| `ended: oldVersion`, there is a newer one for this phone | NodeDesk on this phone is too old for {pc}. [Update] |
| `ended: oldVersion`, this phone has the newest one | NodeDesk on {pc} is older. It updates itself there while nobody uses it. Try again later. |

### The new look of the PC app

Since 2.0.0-preview.12. These words are new there, all others stayed.

| When | Sentence |
| --- | --- |
| `look: name of this PC` | Your devices see it as “{pc}”. |
| `look: connections are off` | Connections are off |
| `look: connections are off, below it` | No device can connect to this PC or send files to it. |
| `look: no internet` | No internet connection |
| `look: a new device` | Added just now |
| `look: this one is here` | Connected to this PC now |
| `look: an older one` | Online, NodeDesk there is older |
| `look: somebody is here` | {device} is connected to this PC |
| `look: two are here` | {device} and {other} are connected to this PC |
| `look: two are here, below it` | They see this screen and can use the pointer and the keyboard. |
| `look: more are here` | {count} devices are connected to this PC |
| `look: one of them is heard` | Programs on this PC hear the microphone of {device}. |
| `look: many devices` | Find a device |
| `look: full screen` | Exit full screen |
| `look: an offer of files` | Copied on {pc}. Save it on this PC? |
| `look: first step` | Sign in here. Your browser opens for it. |
| `look: second step` | Your phone or another PC. Open berkkarabacak.github.io/nodedesk there and sign in too. |
| `look: no other device` | Install NodeDesk on your phone or on another PC. Sign in there with the same account. The other device appears here by itself. |
| `look: folder`, setting | Save received files in |
| `look: message`, setting | Tell me when files arrive. A message of Windows says who sent them. A click on it opens the folder. |
| `right-click: setting` | Send files with a right-click. The menu of files and folders gets an entry for your other devices. Windows 11 shows it under Show more options. |
| `right-click: one other PC`, in Windows | Send to {pc} with NodeDesk |
| `right-click: several PCs`, in Windows | Send with NodeDesk, and behind it To {pc} for each |
| `right-click: connected now`, in Windows | Send to {pc} with NodeDesk, beside the menu for all |
| `right-click: refused` | Your files were not sent. The text says why, for example: Too many files are waiting for {pc} already. Try again when some of them are there. |
| `right-click: not there after 3 seconds` | {what} to {pc}. NodeDesk tells you when everything is there. Or what it waits for, as in `post: waiting` |
| `look: lid`, setting | Stay on with the lid closed. Now this PC sleeps when you close the lid, and your devices cannot reach it. |
| `update: before somebody asks` | NodeDesk updates itself. |
| `update: looking` | NodeDesk looks for a newer version. If there is one, it is loaded now, and that can take a few minutes. |
| `update: nothing newer` | This is the newest version. |
| `report: setting` | Save a report. What NodeDesk did last, if something does not work. Without names, addresses or anything you typed. It stays on this PC. |
| `look: picture`, setting | Automatic, Less data or Sharpest |

Since 2.28.0, the start page of January 2027 (issue 95). Each PC that is there has a card, and one row opens for all others. A card has no word for "Online", because its dot says it, but a screen reader hears it. "Send files" stands in the menu behind "...", and for a phone also beside it.

| When | Sentence |
| --- | --- |
| `start: title` | Computers |
| `start: how many are there` | {count} online |
| `start: not known yet` | Looking… |
| `start: none is there` | None online |
| `start: the row with the others` | Other computers |
| `start: the same, with a phone in it` | Other devices |
| `start: the plus` | Add a computer |

Since 2.0.0-preview.14, with tabs:

| When | Sentence |
| --- | --- |
| `tabs: the start page` | Home |
| `tabs: the plus` | Open another PC |
| `tabs: the plus, looking` | Looking for your PCs… |
| `tabs: the plus, nobody` | No other PC is online. |
| `tabs: the plus, the start page` | All devices |
| `tabs: a PC that has a tab, its button` | Show |
| `tabs: for a screen reader, waiting` | {pc}, connecting |
| `tabs: for a screen reader, over` | {pc}, not connected |
| `tabs: the cross` | Close {pc} |

Since 2.0.0-preview.17, in **More**, in the bar of another PC, and in the settings under **Past connections**. Since 2.7.0 the one about the loudspeakers is under **Sound**. The ones about a black screen came with 2.1.0, the ones about the way with 2.9.0:

| When | Sentence |
| --- | --- |
| `speed: slow` | Slow connection |
| `speed: verySlow` | Very slow connection |
| `way: direct` | Directly connected to {pc}. |
| `way: other` | No direct way to {pc}. Everything goes through a server on the internet and takes longer. |
| `way: vpnHere` | No direct way to {pc}. Everything goes through a server on the internet and takes longer. This device uses a VPN, which may be the reason. |
| `way: vpnThere` | No direct way to {pc}. Everything goes through a server on the internet and takes longer. {pc} uses a VPN, which may be the reason. |
| `silent: the switch` | PC: Silent there. The loudspeakers of {pc} are off while you are connected. Phone: Keep the PC silent. Its loudspeakers are off while you are connected. |
| `dark: the switch` | PC: Black screen there. Nobody near {pc} can see what you do. Any key on its keyboard shows its screen again. Phone: Black screen there |
| `dark: it is, on the phone` | The screen of the PC is black now. Any key pressed there shows it again. |
| `dark: not any more` | The screen of {pc} can be seen there again. Somebody pressed a key, or Windows shows its lock screen. |
| `dark: not possible` | {pc} cannot make its screen black right now. |
| `visits: nobody yet` | No device has used this PC yet. |
| `visits: the list` | These devices used this PC. The list stays on this PC and ends after 100 lines. |
| `more: size` | Whole picture, Original, 150 % or 200 % |
| `more: keys` | Start menu, Last window, All windows, Show the desktop, Task manager |
| `more: the button for a picture` | Save a picture |
| `more: a picture was saved` | {name} is in your Downloads folder. |

### More about what people see

The sentence for `helper: ready` is there until somebody has said something. What comes as a `helperLine` is shown as it is, and the sentences for that are in `crates/helper`. If the helper ends with a question, there are buttons for Yes and No. While it works, the last step and the button Stop stay visible even if the rest is closed, and at the end the rest opens again, but not before the person has closed the phone's keyboard.

When Android itself reports no network, the phone says "This phone has no internet connection." in place of the sentences for `connecting`, `reconnecting` and `unreachable`. It cannot know then whether the PC would answer. For the same reason the list never says "Offline" while this phone has no internet connection, and after a break not before the PCs were asked again.

**Look.** Dark on both devices. Since 2.28.0 the PC app has the colours and letters of a design kit: background `#050c11`, cards `#101b23`, lines `#26343d`, text `#f7f9fa`, quiet text `#abc0ca`, accent `#50f5b7` with `#031912` on it, warnings `#f1c16f`, errors `#ffaba9`, letters Inter, which NodeDesk brings. They stand in `tailwind.config.js`. The phone app still has: background `#09090b`, cards `#18181b`, lines `#27272a`, text `#fafafa`, quiet text `#a1a1aa`, one accent `#6ee7b7` with `#022c22` on it, warnings `#fcd34d`, errors `#fca5a5`. Corners 16. The phone uses its own font. The pages of the phone app have a few more shades and slightly larger corners, all of them in `Look.kt`: rows that belong together are one card with corners of 18 and a thin line between two rows. A person may choose the colours of the phone's wallpaper for the pages. What lies around the picture of a PC always keeps the usual ones. Green is only for what is there or on now, and for the main button, yellow for connections that are turned off. Every text has a contrast of at least 4.5, and a test checks that. The button for signing in follows the rules of Google and looks the same on both: white `#ffffff`, edge `#747775`, text `#1f1f1f`, the coloured letter in front of the text.

**The PC app** has one main page. Signed out, it shows the button for signing in and one sentence. Signed in, it shows two things. First this PC: its name, whether the others can connect to it, and which devices are connected now, with a button to end that. If there are several, the button opens a menu: each one alone, or all. Then the other devices of the account. A PC that is there has a card with a picture, its name, and buttons for its folders and for connecting. The whole card connects. The picture is one of two that NodeDesk brings, in several colours, and never one of the screen. All others stand behind one row that opens: PCs that are not there or are turned off, with the button for connecting because that can wake them, and phones, with the button for sending files. While nobody knows yet, a PC that was there last keeps its card. The row opens by itself when no PC is there, for a search, for files that are held over the window and for a device that was just added. Each device has a menu with Send files, Show folders, Rename and Remove. The key `/` or Ctrl+F opens the search, the plus says how another device is added, and the round sign with the first letters shows the e-mail address of the account. Signing out is in the settings. Settings hold the switches, and a page of their own for the helper, where the person puts in the key for the AI service. Each PC that is open has a tab in one row at the top, next to the start page, and the controls of the one in front are at the right end of that row. The arrow keys, Home and End change the tab, Delete closes it, and keys go to another PC from everywhere, see below. Next to the picture of another PC there is a place to talk to the helper there. **More** has what is needed less often: the size of the picture, keys that Windows here would take for itself, and saving a picture of the other screen where received files go. An enlarged picture moves when the pointer comes near an edge, and the PC sends as many pixels as are shown. The bar says when the connection is slow, with the numbers of the phone: the middle one of the last five times to the PC and back, 150 ms or more for slow and 400 for very slow. Two extra tools stay because nothing needs to be installed for them: voice control, and opening Windows Remote Desktop. Closing the window leaves NodeDesk running next to the clock, because the phone could not connect otherwise. Removed in version 2: the account and private network, the separate streaming programs, internet support with its relay, the local network tools, and sending the microphone of one PC to another.

**Windows of their own.** Since 2.19.0 a tab can become a window: with a right-click on it, by pulling it out of the row, or under **More**. **Open each PC in its own window** in the settings does it for every PC from the start. The window has the name of the PC, so the taskbar and Alt+Tab show each one. It has the same bar as a tab, a house that leads to the start page, and a button that makes it a tab again. Nothing is connected anew in either direction. The next page begins with a whole picture, and what has been copied, the black screen and the sound stay as they were. Closing the window ends the connection to this PC only. Closing the window with the tabs leaves the others open. NodeDesk remembers for each PC where its window was, and puts it on a screen that is there.

Every window that can be seen gets pictures and sound. Keys, the clipboard and the microphone go only to the PC in the window that the person uses, never to two. `apart.rs` has the windows and the way between them, and `Own.tsx` is their page.

**Keys for going to another PC.** Since 2.19.0 the settings have a part **Shortcuts**. Ctrl+Alt+Page Down and Page Up go to the next open PC and the one before, and Ctrl+Alt+1 to 9 to a certain one, in the order of their names. They work in every window of NodeDesk, in full screen too, and lead to a tab or a window, whichever it is. A PC that is not open is connected. Each of them can be changed or taken away. There must be two of Ctrl, Alt and Shift in it, because one alone belongs to the programs on the other PC, and the same keys cannot be there twice. `jumps.ts` has the rules.

**Minimising.** Since 2.2.0 a minimised window leaves the taskbar, and only the icon next to the clock stays. A click on it shows the window as it was. Unlike closing, nothing ends: tabs stay connected and send no pictures and no sound meanwhile. If the taskbar did not take the icon, the window stays in the taskbar, so nobody loses it. After an automatic update, only a window that somebody could see comes back.

**Fingers.** A phone begins as a **Touchpad**: the pointer can be seen there, and no finger hides it. Whoever would rather tap on the picture itself chooses **Touch**. The PC app begins with **Touch**: the pointer goes straight to the place where the person's own mouse is, or their finger on a touch screen. In its settings, **Fingers on this screen** can be changed to **Touchpad**. A mouse always works the same.

Both ways to a right-click work in both modes: holding, and a tap with two fingers. The phone buzzes when the finger has rested long enough, and the click comes when it is lifted, because holding and then moving means something else: a drag on the picture, the pointer on the touchpad. What a finger slips on the way does not count. On the touchpad, a finger that lies there longer wants nothing. The pointer of the PC keeps one size on the phone, whatever its shape, and zooming in does not enlarge it.

- **A tap** on the picture presses and lets go in the same moment. Only on the touchpad the button stays down for a moment, because a tap and a drag at once moves things there.
- **A finger that rests on a button** of the app, for example to speak, does not disturb the others. Android tells a view nothing about a second finger then, so the page brings the fingers to the picture itself (`RemoteView.besides`), and `Landed.kt` knows which of them count.
- **Two fingers** scroll. On the picture they move it instead when it is zoomed in. A person can give a movement to the left or to the right an action. It then happens once per movement, after 48 dp and only if the way is clearly sideways, and up and down go on scrolling. A zoomed picture in **Touch** still follows the fingers. The touchpad has never moved a zoomed picture that way, so the action works there too.
- **Zooming goes to the fingers** in both modes: the place of the PC between them stays between them. Nothing pulls the picture back to the pointer afterwards, also not a late message about it. If the pointer of the touchpad cannot be seen when the last finger is lifted, it moves to the nearest place that can, once and without a click.
- **Three fingers** tap for one middle click. A swipe to the left goes to the next desktop of Windows and one to the right to the previous one, so what is on the PC follows the fingers. Up shows all windows, and down does nothing. A finger that comes later than 150 ms after the second does not count as the third one, and the action of two fingers waits until then or until one of them is lifted. After an action, a finger that comes back while others still rest does nothing for a second, so a hand that leaves the phone never clicks.
- **What a person can change** is in `Choices.kt`: `Feel` for speeds, times and distances, and an action for holding, for taps with two or three fingers and for each swipe with two or three, separately for the two modes. Only what is not as at first is saved, by name, and a version skips the names that it does not know. `Gestures.kt` knows nothing of Android, so the field for trying in the settings uses it as it is.

**The keyboard of the phone** opens by itself after a tap on a field for text, see "Fields for text" above. `Fields.kt` decides when: at least 300 ms after the finger was lifted, because a second tap may follow, and never later than 2.5 seconds after it. It stays closed if anything was touched since, if a real keyboard is connected, and while the helper, the toolbar, the help or the settings are open. It never closes by itself. If the person closed it, only their next tap on a field opens it again. If Android does not show it, the phone asks once more after 1.5 seconds and takes the key row away after 4.5. The log of the phone says when it was asked for and when it came. If it is open already, the picture only moves so far that the field can be seen above it. It does that until the person moves or zooms the picture, and nothing else that covers the lower edge moves it. One touch closes it: the key at the right end of the key row, which never scrolls away, or pulling that row down. Holding the round button opens and closes it, and so does one touch on **Keyboard**, in the bar or beside the round button. None of this sends anything to the PC.

**A silent PC.** Since 2.0.0-preview.17 a viewer can ask with `quiet` that the PC plays nothing aloud while it is connected, whether it hears the sound itself or not. The PC says `quiet: true` in `welcome` if it can. It mutes the device that Windows plays on, also when that becomes another one, and switches back on only what it muted itself. Somebody at the PC can turn the sound on again at any time, and then it stays on. A small program of NodeDesk waits beside it and puts everything back if NodeDesk ends without doing so. On the PC the choice is kept for each PC, on the phone for all of them.

**A screen that fits the phone.** Since 2.18.0 a viewer can ask with `fit` that the screen of the PC takes a size and a scaling that suit it. The PC says `fit: true` in `welcome` if it knows that. The viewer says how many pixels it has for the picture and how many of them are in an inch, and sends that again when it is turned or folded. The PC takes the best size out of those that the screen knows, turned if it has to be, and answers with `fit`: what it is now, and what else there is. With `size` and `scale` the viewer asks for one of these. No driver is needed, but the shape is not always exactly the one of the phone. The PC chooses no size over 1920 by itself, because the automatic quality sends no larger picture. Text gets as large as it is good for the distance of a phone, but at least 600 points of height stay for windows. One device decides at a time, and the others hear `on: false` with `taken`.

**The exact shape, if nobody sees the screen.** Since 2.26.0 a phone asks for that by itself. `unseen: true` in `fit` means: only as long as the PC shows its [virtual screen](virtual-screen.md). The PC keeps the wish. On a real screen it answers `on: false`, and when the lid is closed later, it follows the wish and says so. The virtual screen learns the size that has the shape of the phone to the dot: text is as large as above, and the picture has at most 1920 x 1200 dots in all (`PLAIN`), so the automatic quality sends it as it is. A PC that knows this says `unseen: true` in `welcome`. A viewer does not send such a wish to any other PC, because that one would change a real screen. The same wish can be in `hello` as `fit`, without `on`. Then the PC opens the screen only after it has the right shape, and nobody sees two pictures one after the other.

**Back to how it was.** The screen gets its own size, scaling and windows back at once when the person turns this off, and a minute after the connection has ended, so that a short break does not make it jump twice. What was before is in the file `screen` in NodeDesk's folder until then. A small program of NodeDesk waits beside it and puts everything back if NodeDesk ends without doing so, and the next start does it too. Windows never saves the size, so it is also gone after a restart. Nothing is changed if Windows could not make the present size again, for example because its monitor was just unplugged. What somebody else changes meanwhile stays. The code is in `crates/controls/src/fit.rs`. The phone keeps the choice for all PCs, and only for itself, because every phone is another one. It waits until it has not been turned for a second.

**A black screen.** Since 2.1.0 a viewer can ask with `dark` that all screens of the PC are black while it is connected, so nobody near it sees what happens. The PC says `dark: true` in `welcome` if it knows that, and answers every wish with `dark` and whether the screens are black now. Windows changes the colours behind the place where NodeDesk reads the picture, so the viewer sees everything as always, no driver is needed, and nothing can come in front of it (`crates/controls/src/dark.rs`). If NodeDesk ends, for whatever reason, Windows takes the change back. Whoever is at the PC has the last word: any key pressed there shows the screen again, and so do the lock screen, a permission question of Windows, and a program that runs as administrator once somebody uses it at the PC. The viewer hears `dark` with `on: false` then, and nothing makes the screen black again by itself. Mouse and keyboard at the PC go on working. The wish lasts for one connection and its short breaks, and no device remembers it. As long as one viewer wants it, it stays.

**The microphone of the phone.** There is a button for it only if the PC says in `welcome` that it can use it, and that needs a virtual sound cable: a playing end and a microphone of the same virtual device. NodeDesk plays the voice into the playing end, makes that microphone the usual one of Windows, and makes other programs silent that play into the cable. Some programs have a microphone of their own in their settings and would not hear the person. So as long as the device is heard, NodeDesk switches off every other microphone that a program is listening to, and such a program goes to the usual one. A microphone stays on if a program passes on what it hears there into the cable. What was changed is in the file `microphone` in NodeDesk's folder until it is undone. If the person at the PC chooses another microphone meanwhile, it stays. The code is in `crates/controls/src/voice.rs`.

**A virtual microphone for every PC.** Since 2.12.0 NodeDesk brings one along. Nothing is installed until somebody asks for it: in the settings of the PC, on its first page, on the phone, or under **Sound** of another PC. Since 2.17.0 the phone offers it once for each PC with a button on the picture, unless its microphone is off, and the first page of the PC does so until somebody closes that line. The PC says `cable: true` in `welcome` if it has none and can set one up. The device sends `cable`, and the PC answers with `cable` and a `state`: `working`, `ready`, `restart`, `refused` or `failed`. Windows asks for an approval at that PC, and nobody can give it from another device. The usual loudspeaker and microphone stay what they were. A PC sets it up only once at a time. The cable comes from another maker, whose terms ask that people can see that, so its name stands in one line of the settings. That is the only exception to the first rule of this page. The cable has its own entry in the list of apps in Windows and stays there when NodeDesk is removed (`crates/controls/src/cable.rs`).

**When it is on.** It goes on by itself, like the microphone of a laptop. The first time, after the help is closed, the phone says once what this means and then Android asks. Whoever gave Android's permission before, for example in 2.0.0-preview.10, is not asked and only sees the words of the sign. **Not now** and **Don't allow** count as off, and nobody is asked again by itself: the button still works, or says what to do. A question without an answer comes again. So does one whose answer has ended, for example **Only this time**. Turning it off counts for this and all later connections until the person turns it on again. Putting all settings back does not turn it on. If they were at another way before, it goes on by itself again then, with the words of its sign. The settings have two other ways: only when the button is pressed, for one connection, and only while a finger holds it. One connection lasts until somebody ends it, also when it breaks in between. The settings let Android ask too, and lead to its page if it was refused there. A gesture for the microphone only says so if the PC cannot hear a phone. It is never on without the permission of Android, while nobody sees the page of the PC, while the connection is being repaired, or while the person dictates to the phone itself. Afterwards it comes back without a word. It stays on when the PC gets locked. Whoever comes back to a locked PC is heard again once it is unlocked. If it fails, the phone tries once more after 2 seconds, then it says so and waits until the person tries it or comes back, or until there is a new link to the PC. Once it has worked for a minute, an old failure does not count any more. All of these rules are one function with a table of tests, `next` in `Microphone.kt`.

**The microphone of a PC.** It is on from the start when a PC is opened, if that PC can hear it. The switch **Use my microphone on PCs I open** under **Settings → Using another PC** turns this automatic start off. Turning it off under **Sound** keeps it off for that PC in later connections and after a restart; turning it on again forgets that choice. These choices stay on this PC with the chosen microphone and loudspeakers, and every window sees the same. If the other PC ends the microphone, only that connection is off and nothing is saved. Only the PC used last hears it, only while it is connected and seen. A missing microphone or a refusal of Windows says nothing during an automatic start; **Sound** says so when somebody opens it.

**Speak to type.** Since 2.4.0 a person can speak instead of typing on the phone, on every PC and without a virtual microphone. The button **Speak to type** makes the phone listen. Either the PC or the speech service of the phone turns the words into text, see below, and NodeDesk types what is certain where the cursor of the PC is, with a space after it. The PC gets it as `text`, as from the phone's keyboard, so its older versions can do it too. A bar at the top shows how loud it is and what was understood so far, with **Enter**, **Stop** and, if the phone has several languages, the one that is spoken. It listens from the first press to the second, also through long pauses. It stops by itself only if nobody has spoken for 10 minutes or nobody can see the page of the PC any more. A speech service ends after a short silence, so since 2.11.0 NodeDesk takes up the sound itself on Android 13 and newer and passes it on: if the service ends, the next one gets what was said meanwhile, and the bar does not change. The sound is only in memory, 30 seconds at most. The media sound of the phone is off for a moment at the beginning and the end, so that the beep of the service is not heard. What the person has seen is typed, also if it never became certain. Meanwhile the programs on the PC do not hear the phone and its sound is off, so nothing arrives twice. On a PC without a virtual microphone this button stands in place of **Microphone**. NodeDesk itself gets only the text and never writes it down. The rules are in `Talk.kt`, the sound in `Tape.kt`, the way to the speech service in `PhoneEars.kt`: it takes the best service first and tries another way if the first does not work at all.

**Who turns speech into text.** Since 2.12.0 people choose that in the settings of the phone: **NodeDesk on the PC**, which is how it begins, or **This phone**. The PC lists the languages it knows as `speech` in `welcome`, now English, Spanish, Italian and Portuguese. If it does not know the language that is spoken, is older or fails, the phone's service does it without a question, and after a failure for the rest of the connection.

- **On the way.** The phone opens a one-way stream with the byte `SPEECH`, then a record with `turn` and `language`, then the sound as for the microphone: 16,000 samples a second, 16 bits, one channel. The end of the stream is the end of the speech. The PC answers with `speech`: `turn`, `text`, and `sure` if this part does not change any more. The next text begins after it. `end` is the last one. An `end` before the phone has stopped means that the PC could not do it. Each start has a new `turn`, so an answer that comes late counts for nothing.
- **On the PC** a small program does the work, `nodedesk-speech.exe`, one for each speech. It gets the sound from NodeDesk and gives back lines of text, has no way into the network, and writes nothing down. It compares its two models with their SHA-256 before it reads them. If it crashes, NodeDesk goes on. It is ready in a quarter of a second, and the phone sends what was said before that too.
- **Typing** is still up to the phone. The text goes back to it, the person sees it there, and what is certain is sent as `text` like before. So it lands where the person tapped last, also in a program with the rights of an administrator.

The phone's half is in `PcEars.kt`, the PC's in `crates/host/src/speech.rs` and `crates/controls/src/speech.rs`.

**Its sign.** As long as the microphone is on, a green dot is on the page, also beside a notice, and in the settings at the end of the title. The first time in a connection it has words for 4 seconds. If it goes off before they are over, they come again with it. The dot lies where it covers nothing of the PC: beside the camera, or on the free part above or beside the picture. Only if the picture fills the whole phone does it lie on it, small, in the middle of the upper edge. A tap on it opens a card with the button **Turn off**. Nothing else there turns the microphone off, neither closing the card nor ignoring it. The PC shows it too, in its window and at the icon next to the clock, as long as it is on. The message of Windows comes only once in a visit, and a break of less than a minute does not begin a new one.

**The sound check of the PC app.** Since 2.2.0 the button **Sound** over the picture of another PC opens a list with everything that a meeting needs. For both directions it shows which loudspeaker and which microphone each of the two PCs uses, with a bar for how loud it is now, and another one can be chosen.

- **On the other PC.** `check` with `on: true` asks for `devices` and then about ten `levels` a second, until `on: false`, `pause` or the end of the connection. The PC says `check: true` in `welcome` if it knows that. Its own microphone is open for that time, because Windows measures it only then. What it hears is thrown away at once, and only a number from 0 to 100 goes over. `choose` changes the device for all programs of that PC, as the settings of Windows do, and it stays so afterwards. The ends of a virtual cable are left out unless one is used. While programs hear a device through the cable, another microphone cannot be chosen (`crates/controls/src/check.rs`, `crates/host/src/check.rs`).
- **The test sound.** `chime` plays two short tones on the other PC. They come back with its sound, so hearing them proves the whole way.
- **On this PC.** The page itself plays the sound and opens the microphone (`src/lib/sound.ts`, `microphone.ts`, `devices.ts`). A choice counts only for NodeDesk and is kept by the browser part of the window, because only that knows these ids. If the chosen device is gone, the one of Windows is used.
- **The microphone of this PC.** Programs on the other PC hear it as they hear a phone, with the same messages and the same virtual microphone. It is off until the person turns it on in that list, and off again in the next connection after the tab was closed. As long as it is on, the button **Sound** has a microphone in the colour of the app, also in a bar that is too narrow for the button otherwise. Until 2.6.0 there was a button of its own. While the tab is not in front, the window is minimised or the connection is broken, it is closed and comes back afterwards. The window may use only the microphone, and Windows has its own switch for that.

**The clipboard over the picture of another PC.** Since 2.2.0 the button **Clipboard** shows what can be pasted on both PCs now, and which of them it comes from: the first 2,000 characters of a text, a small picture, or the first 20 files. Since 2.7.0 it also says when that was, how long the text is, how large the picture is, and how large the files are. Of up to 6 files that were copied on this PC it shows what is in them, if the Explorer has a preview for them. What is only in the cloud is not loaded for that, and after 0.8 seconds the rest comes without a size or preview (`crates/controls/src/preview.rs`). There is no list of older things. It is only in memory, until something newer is copied, sharing is turned off or the tab is closed. The page hears `board` when it changes and gets the content only when somebody opens the list. What is private is never read, so only a sentence says that it stays (`src-tauri/src/board.rs`).

**The voice on its way.** Where the network costs by the amount, the phone sends nothing after 3 seconds of silence, and the first words after it bring up to 100 ms from before along. The stream stays open, and the PC takes holes of any length (`apps/android/core/src/quiet.rs`). Clicks and keys go before the voice. If a line cannot carry the voice, new words are lost instead of coming later and later: the phone sends a stream with nothing in it (`MARK`) behind the voice and sees from its arrival whether the words before it got through. Older PCs read past it. Android would keep this recording to NodeDesk alone, and speaking into the phone's keyboard would give silence. So the app says that it is not private, from Android 11 on. If two ordinary apps record at once, Android still lets only the one in front hear something.

**The phone app** shows the same button first. With it comes what has to happen on the PC, and a button that sends the address of the website to oneself. Signed in, it has the list with the PCs. All PCs are rows of the same size in one card. The one that was used last is the first and stays it while the list is open. A tap on a PC connects, also if it seems to be offline. Pulling the list down asks all PCs again, and from 8 PCs on there is a field for finding one. Each row has a dot for whether the PC is there, a small button for connecting if it is, and a menu, which also sends files. The page shows only the PCs: a button at the top opens the list of files that were sent or came, as long as there are any. A new version is only a dot at the button for the settings, where it comes first. That an update worked is not announced. What the phone knows from last time is there from the first moment. Next to it there are the remote screen and the settings. Since 2.14.0 the settings are a short menu that fits on one screen, and each entry opens a page of its own: the account with the other phones and signing out, touch and pointer, shortcuts (since 2.19.0), keyboard and clipboard, toolbar and buttons, picture, sound and microphone, this phone, new versions, and a page about NodeDesk. Titles are small on all pages, so the content has the room. The settings also open over the picture. A connection goes on behind them, and a change counts there at once.

The remote screen has a bar below the picture when at least 120 dp are free there, and keeps it until less than 88 are. Otherwise a round button stands on the picture and can be moved. Both open the same menu. When the connection is lost, the last picture stays, darker and without taking taps. A small sign says so, and after 8 seconds a card offers to try again. The helper opens below the picture, or beside it when the phone lies, and the picture gets the rest. Instead of typing, people can speak: the phone's own page for that turns it into text, which can be changed before it is sent.

**The sound check of the phone.** Since 2.4.0 **Sound check** in the menu of the round button opens a card that shows how loud it was in the last seconds. For the voice there are two: what the phone hears, and what arrives in the virtual microphone of the PC. For the sound there are two as well, and **Play a test sound**. Below the first two stands in plain words whether the voice arrives, and what to do if not. It says that nothing arrives only after somebody has spoken for 1.5 seconds. The phone sends `check` while the card is open. An older PC says nothing, and then only the phone's own bars are there. All levels count the same: 0 is a thousandth of the loudest, 100 is the loudest, and equal steps sound equal (`loudness` in `crates/wire`).

**Shortcuts.** The keyboard, speaking and the microphone are one tap away in both positions of the phone. In the settings people choose up to four of keyboard, speak to type, microphone, right-click, settings, filling the screen, paste and their own shortcuts, or none. They stand beside the round button. The bar gets those that it does not have anyway, and its other buttons make room for them, so nothing is there twice. `Shortcuts.kt` finds the place beside the round button: along the edge of the phone and away from its nearest end, else as a square or a line. The place of the microphone's sign stays free. While somebody types, the field stays free too, or at least the line that was tapped if the field is too large. If there is no room, the other side of the phone is tried, then less of the field stays free, then the last shortcut is left out, and at the end a large round button becomes smaller. Each shortcut is 48 dp large, with 8 dp in between. Any of the buttons can be dragged. All of them move together then, as they stand, and nothing is pressed. While they slide to another place they take no taps, and for 0.4 seconds after the keyboard, the help or the settings have opened or closed nothing does: the second tap of two was meant for what was there before. If the microphone is only on while its button is held, a finger that rests on it for 150 ms speaks, and one that moves before that drags.

**My shortcuts.** People can make up to 20 shortcuts of their own, for example to start their own scripts on the PC. One has a name of up to 24 characters and its keys: any of Ctrl, Alt, Shift and Win, and one other key, or Win alone. F13 to F24 are there too, because no keyboard has them. Each can be the action of any gesture in both modes, and a button beside the round one or in the bar. That button shows the name, or the first letters if it is longer than five characters, and screen readers say all of it. The page of a gesture can make a new one and uses it at once. A new one begins with the choice of its key, because hardly any goes without one. `Mine.kt` has the rules and `MinePage.kt` the pages.

**Going to another PC.** Since 2.19.0 the settings have a page **Shortcuts**. Its first part is for changing between PCs: next open PC, previous open PC, show the open PCs, and one line for each PC of the account. A tap on one of them chooses its gesture, which then counts for touchpad and touch, and a PC can have a button beside the round one too. A PC that is not open is connected. What gestures do and one's own shortcuts are on the same page. Saved is the id of the PC (`Pc:…`), so a new name changes nothing, and what leads to a PC that is gone does nothing.

The keys go down in the order Ctrl, Alt, Shift, Win and then the other key, and come up the other way round, with nothing in between. Letters are sent as keys and not as text, so they work with a keyboard of any language on the PC. Two are refused: Windows does not accept Ctrl + Alt + Delete from an app, and Win + L would lock the PC. The name stays on the phone and never goes to the PC or into a log. Gestures and buttons keep only a number (`Own3`), so older versions skip it. If one is deleted, the gestures that used it do again what they did at first, and its button is gone. **Put everything back** leaves the list as it is.

## Trying it without a second device

`crates/host/examples/pc.rs` is a PC without a window. It can pretend its screen, pointer and sound, and takes commands over a local port. `crates/host/examples/look.rs` is a viewer without a window that saves what it sees. Their first lines explain how to use them. Both sign in to the pretended Google of `crates/account/examples/google.rs`, which runs on this PC and knows as many accounts as needed. The PC app uses it with `NODEDESK_HOME=<folder>` and `NODEDESK_GOOGLE=http://127.0.0.1:<port>`: it signs in without opening a browser. The phone app uses it when it was built with `-Pgoogle=http://10.0.2.2:<port>`. Published versions know only the real one.

`crates/helper/examples/service.rs` pretends to be the AI service. It costs nothing and does exactly what the person writes, such as `click 500 300; type hello`. `pc.rs` uses it with `--helper <address>`, and the PC app with `NODEDESK_HELPER=<address>` if it was built for trying things out.

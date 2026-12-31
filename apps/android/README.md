# The phone app

NodeDesk for phones with Android 9 or newer. It has two halves:

- [`app`](app/), in Kotlin: the pages, the fingers, the keyboard, the pointer.
- [`core`](core/), in Rust: the connection, the picture, the sound and the microphone. It uses the same [`crates`](../../crates/) as the PC.

What they say to each other is written down in [one app on each device](../../docs/one-app.md), section "Contract: phone app".

## Build it

You need JDK 21 (at least 17), the Android SDK 36 with NDK 27.1.12297006, stable Rust with Cargo, and Node.js 24. `ANDROID_HOME` must name the folder of the SDK. In this folder:

```bash
rustup target add aarch64-linux-android x86_64-linux-android   # once

./gradlew lint test
./gradlew installDebug      # for trying it out, on the connected phone
./gradlew assembleRelease   # app/build/outputs/apk/release/app-release.apk
```

This builds `core` too, for phones (`arm64-v8a`) and for virtual phones on a PC (`x86_64`). The first time takes several minutes.

On Windows the build uses the MSVC toolchain of Rust, unless `RUSTUP_TOOLCHAIN` names another one. If MSVC is not your default, set that variable to `stable-x86_64-pc-windows-msvc` before the first command.

## The key

Android installs an update only if it is signed with the same key as the version before. The published versions are signed on GitHub with the [permanent key](../../docs/releases.md#the-key-for-the-phone-app). Without that key, release builds are signed with the ordinary Android debug key of the PC that built them. That is good enough for trying them out, but they must not be published: Android would not install them over a published version.

With a key, set these before `assembleRelease`. The key and its password never belong into Git.

Google asks for the key too: it only signs people in to an app whose name and key it knows, see [releases](../../docs/releases.md). In every other build signing in does not work, and the app says that this copy of NodeDesk cannot sign in. What Google answered is in the log under `NodeDesk`.

| Variable | Value |
| --- | --- |
| `NODEDESK_KEY` | Path of the key store. The name of the key in it is `nodedesk` |
| `NODEDESK_KEY_PASSWORD` | Password of the key store and of the key |

## Try it without Google

Tests never use a real account. Google can be pretended by a program of [`crates/account`](../../crates/account/) that runs on your PC and takes everybody at their word. An app that is built with its address signs in there, without asking and without the services of Google. Then the list, the connection and the PC are real, see [development](../../docs/development.md).

```bash
cargo run --example google -- 8800                       # in crates/account
./gradlew installDebug -Pgoogle=http://10.0.2.2:8800     # a virtual phone finds its PC at 10.0.2.2
```

The person is ann@example.com until you name somebody else, see `person` below. `assembleRelease` takes `-Pgoogle` too. Without it nothing of this gets into the app, and an app with it must never be published.

With files too: a program of [`crates/files`](../../crates/files/) is a pretended Google and a PC that takes files and sends some. Type `send C:\some\file` there while NodeDesk is open on the phone.

```bash
cargo run --example office -- C:/some/folder             # in crates/files. The port is 8811
```

## Try it without a PC

For looking at pages and states, debug builds can also pretend everything inside the phone. Release builds contain nothing of this.

```bash
adb shell run-as dev.nodedesk.app touch files/pretend   # and start the app again; rm files/pretend ends it
adb shell "run-as dev.nodedesk.app sh -c 'echo remembered > files/pretend'"   # starts with this scene, as after a restart
adb shell "run-as dev.nodedesk.app sh -c 'echo some half > files/pretend'"   # and with this answer about newer versions, see below
```

What the PC would get is in the log under `Pretend`. Every PC of the list can be opened, up to four at once. Each has another colour, and what goes to another one than the first is there once more with its number: `to 2 …`. What the pages get can be decided by hand:

```bash
send() { adb shell "am broadcast -n dev.nodedesk.app/.Orders --es $1 '$2'"; }
send scene some                                                              # see below
send next failed        # how the next change of a name or a removal ends: ok, failed, noInternet or never
send ms 600                                                                  # a slow connection
send event '{"e":"message","message":{"t":"screen","state":"locked"}}'       # any event of the contract
send event '{"e":"link","state":"ended","why":"off"}'
send event '{"e":"message","message":{"t":"helper","state":"off"}}'             # the helper of the PC is turned off
send event '{"e":"message","message":{"t":"files","offer":1,"files":[{"name":"report.pdf","size":2100000}]}}'
send event '{"e":"link","state":"reconnecting"}'                             # the connection is lost. connected brings it back
send event '{"e":"message","message":{"t":"microphone","on":false}}'          # the microphone does not work. The app tries once more
send copy '640 480'     # somebody copies a picture of this size on the PC
send settings '{"phone.shade":"Light"}'   # another phone of the person has changed this, null puts it back
send speak 'Good morning.'   # what the person says after "Speak to type". With … at the end it never becomes certain, !Network ends it
send event '{"e":"message","message":{"t":"welcome","displays":[],"display":1,"check":true,"cable":true,"speech":["en"]}}'   # a PC without a virtual microphone that turns speech into text itself. speak then goes to it
adb shell "run-as dev.nodedesk.app touch files/ears"   # before the start: "Speak to type" uses the real speech service of the phone
adb push voice.pcm /data/local/tmp/voice && adb shell "run-as dev.nodedesk.app cp /data/local/tmp/voice files/voice"   # with files/ears: this voice in place of the microphone. 16-bit samples, 16,000 a second, one channel
send arrives no             # the voice does not arrive on the PC, for the sound check
send event '{"e":"link","state":"ended","why":"off","pc":"2"}'             # about an open PC that is not in front. Without pc it is the one in front
send newer ok           # what there is about newer versions, or how loading one ends, see below
send person ben@example.com                                                  # who signs in with -Pgoogle next time
```

| Scene | What it shows |
| --- | --- |
| `out`, `opening` | Not signed in, and waiting for it |
| `noInternet`, `cancelled`, `ended`, `removed`, `unavailable`, `noServices`, `full`, `failed` | Not signed in, and why |
| `none`, `later` | No other device. With `later` a PC comes after four seconds |
| `phones`, `one`, `some`, `many`, `nine`, `long` | Lists: only phones, one PC, some, many, so many that there is a field for finding one, and long names |
| `checking` | Nobody knows anything about the PCs yet, and they are asked |
| `remembered`, `asking` | What the PCs said last time, without and with questions on their way |
| `silent` | Two PCs answer at once, the third one never |
| `files`, `comes` | Files on their way to PCs, files that wait, and a list of those that were sent and that came. With `comes` a PC sends one to this phone |
| `offline`, `fresh` | This phone has no internet connection. With `fresh` Google cannot be reached, but one PC answers |

The app looks for a newer version one second after the start, and when somebody pulls the list down or taps **Look now**. With `newer` the pretended engine answers to that:

| `newer` | What happens |
| --- | --- |
| `none`, `tooNew`, `offline` | There is nothing newer, or nothing for this Android, or no internet |
| `ok` | There is version 2.9.0. It is loaded in five seconds, and then Android never answers |
| `half`, `checking` | Loading stops on its way, and the page stays as it is |
| `break`, `gone`, `wrong`, `noRoom` | The internet goes away, the version is taken back, the file is damaged, or the phone is full |
| `no`, `blocked`, `otherCopy`, `unfit`, `android` | What Android answers when it gets the file. With `no` the person did not want to |

Whether NodeDesk may install anything is asked for real, on Android's own page.

The pretended PC has a window with a page of text and a line for searching at the bottom. A tap on one of them answers with `field`, so the phone's keyboard opens. A simulated phone usually says that it has a real keyboard, and then it stays closed.

Every phone has another keyboard, so debug builds bring one that writes what it is told: letters, `=Hello` for putting a corrected word in place of the last one, and names of Android's keys, with `+` to press and `-` to let go. Shift counts for the next letter.

```bash
adb shell "ime enable dev.nodedesk.app/.PretendKeyboard && ime set dev.nodedesk.app/.PretendKeyboard"   # ime disable ends it
send type "h i +SHIFT_LEFT -SHIFT_LEFT a l +SHIFT_LEFT DPAD_LEFT -SHIFT_LEFT"   # after the keyboard was opened in the app
```

The see-through keyboard belongs to the page. It needs neither of these two, and its keys are buttons with names like all others.

`bash try.sh` uses the debug app on a simulated phone in this way from the list to a connection and back, in 37 steps, and fails if something is missing or if the app crashed. It takes about 17 minutes, gives the phone a PIN for a moment, removes everything that NodeDesk keeps on that phone, and refuses a real one. The last page, a picture and the log are in `app/build/reports/phone` then.

`bash try-update.sh` builds three copies with the numbers 9.9.8 to 9.9.10 and lets the first one update itself twice on a simulated phone, from a list on your computer. On the way it takes the internet away, takes a version back and hands out a damaged file. The copies know the key of this trial only (`-Pnews`, `-PnewsKey`, `-Pnewer`), and a build with the permanent key refuses all three.

## Where to find what

| File | Purpose |
| --- | --- |
| `NodeDesk`, `Networks`, `MainActivity` | Start the engine, follow the network, leave after ten minutes in the background |
| `Core`, `Wire` | The other half: its methods, its events and the messages to the PC |
| `Files` | Opens files that the person chose, and puts others into Downloads |
| `Pictures` | Copied pictures: reads one for the PC, and keeps the newest one from there so that other apps can paste it |
| `Post` | Files that go to a PC or come from one without its screen: the bars about those on their way, and the list of those that are over |
| `Share` | The page for files that another app shares |
| `Carrier` | Keeps the app alive while files move, and the messages of Android about them |
| `Updates`, `Installer`, `NewsPage` | Newer versions of this app: the rules, the part that needs Android, and the card and the page about them |
| `SignIn`, `Google` | Signing in. `Google` exists twice, `src/google` is the real one |
| `Model` | What the pages show and what a person can do there |
| `Pages`, `SignInPage`, `DevicesPage`, `SettingsPage`, `AboutPage` | The pages |
| `RemotePage`, `Toolbar`, `KeyRow`, `Helper` | What is around the picture: signs, the bar or the round button with the menu, the extra keys, the helper |
| `SeeThrough`, `Letters` | NodeDesk's own keyboard, which lies on the picture and can be chosen in place of the phone's: its look, and its keys, large letters and accents without Android |
| `Mine`, `MinePage` | The shortcuts that people make themselves: their rules, and the pages for them |
| `OpenPcs` | Several PCs at the same time: the button with the name, and the cards |
| `Shortcuts` | Where the round button and the shortcuts beside it stand, without covering the field, the key row or the microphone's sign |
| `Microphone` | When the microphone is on, off, or worth a question: one function with a table of tests |
| `Talk`, `PhoneEars` | Speech becomes text and is typed: when it listens again, when it stops, and the speech service of the phone |
| `Tape`, `PhoneSound` | The sound for the speech service, from the first press to the second |
| `SoundCheck` | The card with the bars, and what it says about them |
| `Status` | What the signs at the top say, in which order, and where the dot of the microphone lies |
| `Choices`, `Actions` | What a person can change and how it is kept, and what gestures, buttons and extra keys there are |
| `Look`, `Groups`, `Room` | Colours, shapes, movements and vibration; cards made of rows, with switches, choices and sliders; how much room a window has |
| `Words` | Which sentence belongs to what happened, and how long ago something was |
| `RemoteView` | The picture and the pointer. Takes fingers, mouse and keys |
| `Gestures`, `Viewport`, `Outbox` | From fingers to clicks, where the picture is, and how often the PC hears about it |
| `Fields` | When the keyboard opens by itself |
| `Writer`, `Typing`, `Keys` | From the phone's keyboard, or a real one, to keys and text on the PC |

Gestures, zoom, typing, the rules of the microphone, the place of the buttons, signing in and messages do not need Android and have tests in `app/src/test`. `GesturesPropertyTest` makes up movements of fingers and checks rules that always hold. If one is broken, it prints the shortest movement that breaks it and the number to repeat it with: `NODEDESK_SEED=5 NODEDESK_ROUNDS=100000 ./gradlew testDebugUnitTest --rerun` tries others. All sentences are in `strings.xml`. A test compares them with the tables in [one app on each device](../../docs/one-app.md), so change both.

# The phone app

NodeDesk for phones with Android 9 or newer. It has two halves:

- [`app`](app/), in Kotlin: the pages, the fingers, the keyboard, the pointer.
- [`core`](core/), in Rust: the connection, the picture and the sound. It uses the same [`crates`](../../crates/) as the PC.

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

## Try it without a PC

For looking at pages and states, debug builds can also pretend everything inside the phone. Release builds contain nothing of this.

```bash
adb shell run-as dev.nodedesk.app touch files/pretend   # and start the app again; rm files/pretend ends it
```

What the PC would get is in the log under `Pretend`. What the pages get can be decided by hand:

```bash
send() { adb shell "am broadcast -n dev.nodedesk.app/.Orders --es $1 '$2'"; }
send scene some                                                              # see below
send next failed        # how the next change of a name or a removal ends: ok, failed, noInternet or never
send ms 600                                                                  # a slow connection
send event '{"e":"message","message":{"t":"screen","state":"locked"}}'       # any event of the contract
send event '{"e":"link","state":"ended","why":"off"}'
send event '{"e":"message","message":{"t":"helper","state":"off"}}'             # the helper of the PC is turned off
send event '{"e":"message","message":{"t":"files","offer":1,"files":[{"name":"report.pdf","size":2100000}]}}'
send person ben@example.com                                                  # who signs in with -Pgoogle next time
```

| Scene | What it shows |
| --- | --- |
| `out`, `opening` | Not signed in, and waiting for it |
| `noInternet`, `cancelled`, `ended`, `removed`, `unavailable`, `noServices`, `full`, `failed` | Not signed in, and why |
| `none`, `later` | No other device. With `later` a PC comes after four seconds |
| `phones`, `one`, `some`, `many`, `long` | Lists: only phones, one PC, some, many, and long names |
| `checking`, `offline` | Nobody knows yet which PCs answer, and this phone has no internet connection |

## Where to find what

| File | Purpose |
| --- | --- |
| `NodeDesk`, `Networks`, `MainActivity` | Start the engine, follow the network, leave after ten minutes in the background |
| `Core`, `Wire` | The other half: its methods, its events and the messages to the PC |
| `Files` | Opens files that the person chose, and puts others into Downloads |
| `SignIn`, `Google` | Signing in. `Google` exists twice, `src/google` is the real one |
| `Model` | What the pages show and what a person can do there |
| `Pages`, `SignInPage`, `DevicesPage`, `RemotePage`, `AboutPage`, `Toolbar`, `KeyRow`, `Look` | What is on the screen |
| `RemoteView` | The picture and the pointer. Takes fingers, mouse and keys |
| `Gestures`, `Viewport`, `Outbox` | From fingers to clicks, where the picture is, and how often the PC hears about it |
| `Writer`, `Typing`, `Keys` | From the phone's keyboard, or a real one, to keys and text on the PC |

Gestures, zoom, typing, signing in and messages do not need Android and have tests in `app/src/test`. All sentences are in `strings.xml`. A test compares them with the table in [one app on each device](../../docs/one-app.md), so change both.

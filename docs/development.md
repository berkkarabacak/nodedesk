# Development

NodeDesk has an engine in Rust that all apps share, a Windows app and an Android app. There is no big common project: every folder builds on its own. Read [one app on each device](one-app.md) first. It has the rules and the contracts between the parts.

## What you need

| For | Tools |
| --- | --- |
| Engine and Windows app | Windows 10 or 11 (64-bit), stable Rust for MSVC with Clippy, Microsoft C++ build tools with the Windows SDK, Node.js 24, PowerShell 7. For the pretended PC also ffmpeg |
| Android app | JDK 21, Android SDK 36 with NDK 27.1.12297006, the Rust targets `aarch64-linux-android` and `x86_64-linux-android`. Builds on Windows and Linux |
| Website | Node.js 24 |

If another Rust toolchain is your default on Windows, set `RUSTUP_TOOLCHAIN=stable-x86_64-pc-windows-msvc`.

## Engine

Run these in each folder of [`crates`](../crates/) that you changed:

```bash
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked
```

Every folder keeps what it built in its own `target`, and that takes several GB each. If the disk is small, `crates/files` can use the one of its neighbour: set `CARGO_TARGET_DIR=../viewer/target`.

`crates/host/tests/whole.rs` connects real viewers to a real host with a pretended PC. Run it after every change to `wire`, `link`, `viewer`, `files` or `host`. Its part `whole/files.rs` puts the host and `crates/files` together as the Windows app does and sends files from PC to PC. Some of its tests measure time, so do not run them at low priority. `Net::Slow` in `crates/link` (feature `pretend`) is a line that carries only so many bytes a second. Tests that need a real screen, a microphone or the internet are marked `ignored`, and the text next to them says what they need.

Two tests measure how files go from PC to PC, and what that does to the picture. Run them after a change to `Window` in `crates/wire` or to `crates/files`. Nothing else may run on the PC meanwhile, and they need up to 2 GB of the disk until they are over:

```bash
cd crates/host
cargo test --locked --release --test whole pictures_stay_smooth -- --ignored --nocapture
cargo test --locked --release --test whole a_gigabyte -- --ignored --nocapture
```

The first one fails if a click takes longer to show beside a file, or if pictures are missing. The second one only prints how fast 1 GB goes in both ways. Both PCs of these tests are on the same computer, so they say nothing about a slow line. The test for that is `a_film_stays_fluent_beside_a_file` in `crates/wire/src/pacer.rs`. `Net::Slow` cannot show it, because it slows down each connection alone.

How much of a network files use is measured over pretended networks that can carry a known amount. Run it after a change to `crates/link/src/fair.rs` or to `Window`. The first line takes a minute and prints a table. The second one lets the network break off four times and compares the file at the end:

```bash
cd crates/files
cargo test --locked --release --test wifi how_much -- --ignored --nocapture
cargo test --locked --release --test wifi gets_through -- --ignored --nocapture
```

`HOME_NETWORK=cable` chooses one of the networks by a part of its name.

## Signing in without Google

Tests and tries never use a real account. A small program pretends to be Google on your computer and takes everybody at their word:

```bash
cd crates/account
cargo run --example google -- 8800      # listens on http://127.0.0.1:8800 until you stop it
```

Its first lines say how to sign in as somebody else, and how to let Google fail. The engine, the Windows app and the Android app can all use it, as described below. A published version knows only the real Google.

## A PC and a viewer without windows

With the pretended Google running:

```bash
cd crates/host
cargo run --example pc -- C:/temp/pc --google http://127.0.0.1:8800 --person ann@example.com
cargo run --example look -- C:/temp/look --google http://127.0.0.1:8800 --person ann@example.com watch 5 C:/temp/seen.h264
```

The first one is a pretended PC, the second one connects to it and saves what it sees for five seconds. With `--real`, `pc` shows this PC instead. The first lines of both files list everything they can do. This is also the easiest way to try the phone app in an Android emulator.

## The browser page

`apps/web` needs the part from `crates/web`, which `npm run native` builds. That takes the WebAssembly target of Rust, the program `wasm-bindgen` in the version that [`native.mjs`](../apps/web/scripts/native.mjs) names, and a `clang` that knows WebAssembly, for example the one of the Android NDK. To try it without Google, with the pretended Google and a pretended PC of Ann running as above, and control from a browser allowed at the PC (its command `browsers`):

```bash
cd apps/web
VITE_PRETEND=1 VITE_PRETEND_PERSON=ann@example.com NODEDESK_GOOGLE=http://127.0.0.1:8800 npm run dev
```

Keep the page in view: a hidden page is drawn only about once a second, and then the PC sends no more than that.

`sh website/publish.sh` puts the page online, in the folder `control` of the website. That server sends no rules for browsers, so they are in `index.html`.

## The helper without an AI service

Trying the helper with a real AI costs money and never does the same thing twice. A small program pretends to be the AI service and does exactly what you write to it, for example `click 500 300; type hello`:

```bash
cd crates/helper
cargo run --example service -- 8900     # listens on http://127.0.0.1:8900 until you stop it
```

Its first lines list everything it understands. Start `pc` with `--helper http://127.0.0.1:8900` to use it. The Windows app uses it with `NODEDESK_HELPER=http://127.0.0.1:8900` when it was built with `--features pretend`, and then accepts every key but `wrong`. It also pretends to be [SkyCUA](skycua.md).

## Programs that run as administrator

`crates/admin` can be tried without the rights of an administrator. Its tests let it pass on nothing, and two tests in `crates/controls` start a program with few rights that stands for NodeDesk. They move the real pointer, so leave the mouse alone meanwhile:

```bash
cd crates/controls
cargo test --test desktop -- --ignored more_rights
```

With the rights of an administrator, `cargo run --example door` in `crates/admin` starts the installed part as NodeDesk does. [`build.ps1`](../installer/windows/build.ps1) does that on GitHub's machines with every setup file.

## Windows app

```bash
cd apps/desktop
npm ci
npm test
npm run look
npm run build
npm run tauri dev
```

`npm run dev` opens the window's pages in a browser at [localhost:1420](http://localhost:1420) with a pretended PC. `npm run look` opens them in a hidden Edge, in windows of many sizes, and looks for text that is cut off or hard to read, for buttons without a name and for lists without room. It takes about three minutes. `npm run look -- settings` opens only pages with this in their name, and `npm run look -- "" C:/pictures` also saves a picture of each. In `apps/desktop/src-tauri`, run the two `cargo` commands from above.

Set `NODEDESK_HOME` to an empty folder to run a second, separate NodeDesk next to your own. It keeps its data and key in that folder and changes nothing in Windows.

Without the file from Google that [releases](releases.md) describes, a build cannot sign in and says so. To try it with the pretended Google, set `NODEDESK_GOOGLE=http://127.0.0.1:8800` and run `npm run tauri dev -- --features pretend`. With two folders for `NODEDESK_HOME`, two PCs of the same person run side by side.

The setup file comes from [`installer/windows`](../installer/windows/README.md).

## Android app

See [`apps/android`](../apps/android/README.md). `bash apps/android/try.sh` uses the finished debug app on a simulated phone.

## Checks for everything

```bash
node installer/names.mjs          # nobody reads the name of another product
```

[CI](../.github/workflows/ci.yml) runs all of this for every change.

## Keep out of Git

Built files, downloaded files, keys, passwords, the file from Google (`apps/desktop/src-tauri/google/client.json`), log files, and pictures of your own screen.

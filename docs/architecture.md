# Architecture

NodeDesk is one app per device. The PC app can be controlled and can control other PCs. The phone app controls PCs. The rules and the contracts between the parts are in [one-app.md](one-app.md). This page shows how a connection runs through the code.

## Signing in

1. The person allows it once: on the PC in the browser, on the phone on a sheet of Android. [`Account`](../crates/account/src/lib.rs) then has a pass for one hidden folder in the Google Drive of the person.
2. The folder has one empty file for each device. Its properties are the entry: id, name, kind of device. `Account` writes the entry of this device and reads all others.
3. Every device reads the list again now and then, and more often while somebody looks at it. The last list is saved in `account.json`, and what the PCs answered last in `seen.json` next to it.

Nothing about a connection goes through Google. The list only says which ids belong to the same person.

## A connection

```text
phone                                               PC
-----                                               --
Viewer::connect ── permanent id of the PC ────────► Host: is this device in the list of the account?
        ◄────────────── welcome: name, screens ──── serve
                                                    ├─ pictures thread: Pacer says "now"
decoder ◄───────────── one H.264 picture ────────── │   Screen::next reads and encodes the newest content
        ── ack ───────────────────────────────────► │   Pacer learns how fast the link is
touch, keys ── input ─────────────────────────────► ├─ hands thread: Controls, pointer shape, clipboard
speaker ◄───────────── AAC packets ──────────────── └─ sound thread
```

- **The newest picture always wins.** The PC reads its screen only when the link has room, so nothing waits in a queue. [`Pacer`](../crates/wire/src/pacer.rs) measures what gets through and sets the bitrate.
- **A still screen costs nothing.** After the last change come three tiny pictures that show nothing new, because some decoders keep a picture until the next ones come. Then the picture is sent a few more times, each sharper, and then not at all.
- **The viewer draws the pointer.** Its position and shape are separate small messages, so it moves smoothly even when pictures are slow.
- **A lost connection comes back by itself** for one minute. Clicks and keys from that time are dropped, because they were meant for a screen that is gone.

## The helper

What the person writes arrives at the PC as a `helper` message. [`crates/helper`](../crates/helper/src/run.rs) takes a picture of the screen, sends both to the AI service and gets the next steps back. It does them through the same thread as the input of the device, takes the next picture, and goes on like this until the AI says that it is done. A gate in between closes as soon as the person clicks, types or presses Stop, so nothing that was still on its way gets to Windows. [`talk.rs`](../crates/helper/src/talk.rs) chooses the AI service. [`claude.rs`](../crates/helper/src/claude.rs) knows Anthropic, which keeps the conversation for some minutes. [`openai.rs`](../crates/helper/src/openai.rs) and [`google.rs`](../crates/helper/src/google.rs) know the other two, and [`whole.rs`](../crates/helper/src/whole.rs) sends them everything every time, with the request to keep nothing. [`skycua.rs`](../crates/helper/src/skycua.rs) knows [SkyCUA](skycua.md), which runs on a computer that the person rents, and waits until that has started. SkyCUA never asks before a step. So [`guard.rs`](../crates/helper/src/guard.rs) does, and [`thing.rs`](../crates/controls/src/thing.rs) asks Windows what would be clicked.

## Programs that run as administrator

Windows keeps input away from them, unless it comes from a program with as many rights. So there is an optional small program, [`crates/admin`](../crates/admin/src/lib.rs), that a task of Windows starts with these rights while a device is connected. [`Controls`](../crates/controls/src/controls.rs) sends what the person does through that program while it is there, and otherwise straight to Windows ([`out.rs`](../crates/controls/src/out.rs)). What the helper does always goes straight.

## Threads and blocking

The link runs in an async runtime. Everything that talks to Windows about the screen, input and sound runs on ordinary threads, one each per connection, and talks to the runtime through channels. They end when their channel closes. `Host` waits for them before the next device gets in, so that no key stays pressed.

## The PC app

[`apps/desktop/src-tauri`](../apps/desktop/src-tauri/) is a Tauri 2 app. `remote.rs` connects the window's commands with `crates/account`, `crates/host` and `crates/viewer`, which share one `Link` and one key. `signin.rs` opens the browser for signing in. The window in [`apps/desktop/src`](../apps/desktop/src/) is React. It shows other PCs with the video decoder of the browser runtime that belongs to Windows. Several can be open: each has a tab, a `Viewer` of its own and a connection of its own, and only the one in front sends pictures.

Voice control is separate: [`voice.rs`](../apps/desktop/src-tauri/src/voice.rs) runs the helper in [`apps/desktop/voice`](../apps/desktop/voice/).

## The phone app

[`apps/android/core`](../apps/android/core/) is the native half: `crates/account` and `crates/viewer`, the phone's video decoder writing straight to the display surface, and sound. [`apps/android/app`](../apps/android/app/) is the Kotlin half: pages, touch, keyboard, and asking Android for the pass to the account.

## Testing without devices

[`crates/host/tests/whole.rs`](../crates/host/tests/whole.rs) runs real viewers against a real host with a pretended PC, all signed in to a pretended Google. [`crates/host/examples`](../crates/host/examples/) has a PC and a viewer without windows. See [testing.md](testing.md).

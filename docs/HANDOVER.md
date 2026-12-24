# Handover

**24 December 2026 · version 2.0.0-preview.2 · test release, registered with Google in test mode**

NodeDesk 2 is one app on the PC and one app on the phone, and people sign in to both with their Google account. Everything that version 1 needed around it is gone: other programs, a private network, services with administrator rights. Read [one app on each device](one-app.md) for the rules and the structure, and [testing](testing.md#results) for what was really tried.

## The goal

A person installs NodeDesk on all devices, signs in with the same Google account everywhere, and it works: the devices see, control and manage each other. Nobody reads or types a code. It should be as simple as the best-known programs of this kind: install, run, done. Nothing else is installed, and no other product's name is shown, ever. [`installer/names.mjs`](../installer/names.mjs) checks the second part.

The other goal is hands-free use with a headset. [Voice control](voice.md) covers fixed English commands.

## State

- **Only invited accounts can sign in.** NodeDesk is registered with Google since 24 December 2026, in the account of its owner and in test mode. Google lets in only the accounts from a list and ends every sign-in after seven days.
- The PC app with its setup file and the phone app are finished and work together. All of it was tried with a program that pretends to be Google. Signing in at the real Google was tried on one PC. [The results](testing.md#results) say what was tried and what was not.
- Nobody has used the phone app on a real phone yet.
- Version 2.0.0-preview.2 is a test release on GitHub, made by hand and not from `main`. The website still offers version 1.8. Copies of version 2 update themselves only when the workflow publishes a newer version.
- The phone app is signed with a test key and the setup file is not signed. Whoever has a test build has to remove it once before installing the first public version.

## Next steps, in this order

1. **Publish NodeDesk at Google**, so that everybody can sign in and stays signed in. It needs the website and its privacy page, see [these steps](releases.md#the-project-at-google). Also look at what a pretended Google cannot show: whether a PC and a phone really see the same list, how long a new device takes to appear in it, and what happens when two devices sign in at the same moment.
2. **Try it on a real phone and over mobile data.** [The list](testing.md#try-it-with-real-devices) takes about half an hour. Fix the first thing that needs an explanation.
3. **Publish version 2 for everybody.** [Some decisions](releases.md#still-to-decide-before-everybody-can-use-version-2) are open, first of all the key for the phone app. The website text for version 2 is in this repository. Publish the release first, then the website.
4. **The lock screen.** NodeDesk runs without administrator rights. So a phone cannot unlock Windows, answer permission questions, use programs that run as administrator, or connect after a restart before somebody signed in. Programs of this kind solve it with a background service that one administrator approval installs. It should be optional, start with the lock screen only, and leave permission questions out until somebody has thought about programs on the PC that would misuse it.
5. **Own servers for finding and forwarding.** The public ones are free, limited and without a promise. Everything about them is in [`crates/link`](../crates/link/src/lib.rs).
6. **A page that controls a PC from a browser.** The owner asked whether this is possible. It is: the library behind `crates/link` also runs in a browser, but there everything goes through a forwarding server. So it needs an own server first, an address of its own, and a switch on every PC that is off until somebody wants it. Nothing of it is built.
7. **A microphone from the phone or the other PC.** Windows needs a virtual microphone for this, which means a driver. Until then, Windows Remote Desktop does it between two PCs.
8. **iPhone and Mac.** `crates/link` and `crates/viewer` have nothing in them that belongs to Windows or Android.

## Version 1

The [published version 1.8](https://github.com/berkkarabacak/nodedesk/releases/tag/v1.8.0-preview.1) still works for the people who have it. Its support server is in [`services/relay`](../services/relay/) and [`deploy/relay`](../deploy/relay/), and [`website/public/relay.json`](../website/public/relay.json) tells it the address. Version 2 replaces it on a PC, but a streaming service that somebody turned on in version 1 stays installed. It can be removed under **Windows Settings → Apps**.

Open pull requests from that time (2, 3, 4, 11 and 13) are about parts that no longer exist. Number 28 adds automatic updates to version 1. Version 2 has its own.

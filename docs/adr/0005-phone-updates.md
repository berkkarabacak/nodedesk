# ADR 0005: NodeDesk for Android offers its new versions

- Status: Accepted
- Date: 2026-12-28

## Context

The PC updates itself ([ADR 0004](0004-automatic-updates.md)). Until 2.0.0-preview.12 the phone did not even say that there was a newer version, so sooner or later the two did not fit together any more, and nobody could see which one was old. Android lets an app install its own new version, but the person has to allow that once, and the app is closed for it. A phone is also often on a network that costs money.

## Decision

- **Same list, same key.** The phone reads the same `latest.json` in the release `updates`. Its entry has the size, the lowest Android and a signature by the key of the project over the file and its name with the version. The name is proved before anything is offered, the file before Android gets it ([`crates/news`](../../crates/news/)).
- **It only looks, it never loads by itself.** It looks one second after somebody opens the app, at most once an hour, and not while a PC is on the screen. It loads after a touch on **Update**, and says before that how large the file is and whether the network costs money. If the network begins to cost money while it loads, it stops and asks again. If the old network comes back first, it goes on by itself.
- **A PC on the screen always comes first.** Loading stops for it and goes on afterwards at the same byte. It also stops while nobody sees the app.
- **The app never closes under somebody who does something else.** If the person has stayed since the touch, the installation follows by itself. Otherwise a button **Install** waits.
- **Only published copies do this.** Android refuses a file from another maker, so a copy that somebody has built on their own has no updates and never looks.
- **Every way out leads to the website.** After three failures, or if the phone does not allow it, the card has a button for it.
- **Phones hear of a version later than PCs.** Publishing writes a second list with the phone app in it, which nobody reads. It takes the place of the first one after somebody has tried the published file over the version before ([how](../releases.md#steps)). A phone app that does not start could not repair itself.

## Alternatives

- **A store.** It would do all of this, but needs an account of the owner, a review for each version, and has rules about apps that control other devices. It stays possible.
- **Only a link to the website.** The person would have to find the file, and Android would ask whether the browser may install apps.
- **Loading at night on Wi-Fi.** Convenient, but it needs a service that runs without the app, and the installation still needs the person.

## Consequences

- NodeDesk has the permission to ask Android for installations. Only [`Installer.kt`](../../apps/android/app/src/main/kotlin/dev/nodedesk/app/Installer.kt) uses it, and only for NodeDesk itself.
- The first version with this has to be installed by hand, like all before it.
- Somebody who can change the releases on GitHub but has no key can hide a new version, or offer one again that was taken back. They cannot offer anything else.
- From 2027 on, [Android wants to know the maker of every app](https://developer.android.com/developer-verification), also of those outside of its store. NodeDesk has to be registered before that, or phones refuse its new versions.
- The check of the signature exists twice for now, here and in the PC app. Both are tested with the same signed example.

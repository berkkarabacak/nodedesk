# Plan: control a PC from a browser

The owner asked for this plan on 25 December 2026. Step 1, the trial, was done on the same day and went well, see [below](#what-the-trial-showed). The owner said yes to the rest on 1 January 2027. Step 2 is done. The page goes to https://berkkarabacak.github.io/nodedesk/control/.

## What it is for

You sit at a computer without NodeDesk. You open the address of NodeDesk, sign in with Google, choose a PC of your list and use it. Nothing is installed there and no code is typed. The PC that you control has NodeDesk, as always.

## How it works

1. **Signing in.** The page asks Google for the same permission as the apps and reads the same hidden list of devices. Google's yes lasts about an hour, then one more click is needed.
2. **Finding the PC.** `crates/link` also runs in a browser, but only by way of a forwarding server. That is enough to say hello and to agree on a better way. The page makes a key that lives only in the open tab, and enters it in the list with a time when it ends. So the PC checks a browser like every other device.
3. **The picture** goes directly between the PC and the browser, over the connection that browsers have built in for video calls. The PC needs a new part for this. It sends the picture as a film, as in a video call, and not as data that the page decodes itself: the trial showed that data gets stuck on a connection that loses some of it. Everything else goes as data, with the messages of `crates/wire`.
4. **If the networks allow no direct way**, which studies see in 10 to 25 percent of connections, everything goes through the forwarding server. The free ones are limited, so the picture is worse then, and the page says why.
5. **The page itself** is mostly there. The viewer of the PC app (`pictures.ts`, `sound.ts`, `hands.ts`, `pointer.ts`, `Viewer.tsx`) already works with what browsers have, the trial used it unchanged. Only the way in and out and the element that shows the film are new.

## The short way

The two sides are in `crates/host/src/film.rs` and `apps/web/src/native/film.ts`.

1. The PC says in its welcome that it knows the way (`film`). The page answers with an offer, `film` with `offer`, and the PC with `film` and `answer`. Both go through the connection that is there already, so nobody else can read or change them.
2. Both ask a public server of Google which address they have on the internet. So Google learns the address of the PC and of the browser, and nothing else.
3. When the way is open, the page says `direct` as its last message over the forwarding server. The PC does the same. What comes over the short way waits for that word, so nothing overtakes anything.
4. From then on the picture comes as a film, and clicks, keys and short messages go the same way. Long messages and the sound stay on the forwarding server.
5. If no way is found within 20 seconds, everything stays as it was. If it breaks later, the connection ends and the page offers to try again.

What was tried is in [the results](testing.md#1-january-2027-control-from-a-browser-not-published-yet).

## How a browser gets into the list

The page makes one more entry in the hidden folder, with these properties: `browser` is its public key as a device has it in `id`, `name` is what the person at the PC reads, such as `Edge on Windows`, and `until` is the time when it ends, in seconds since 1970.

- It has no `id`. So versions of NodeDesk that know nothing of browsers see no device in it and let none in.
- A PC lets it in only before `until`, and not at all if that is more than 65 minutes away. When the time is over, the connection ends within five seconds. When somebody takes the entry away earlier, it ends within about half a minute, as long as Google can be reached.
- The page deletes the entry when it is closed. What stays behind counts for nobody, and the devices delete it after a day.
- The PC says no to everything but the screen of a browser: no files, no folders, no waking of other PCs, no orders to the AI helper, no other microphone or loudspeaker, no virtual microphone. Its clicks and keys do not reach programs that run as administrator. It hears that the PC is locked, and sees nothing of the lock screen.
- `host` keeps the switch as `browsers` in `devices.json`. It is off at first, and off as long as connections are off.

## Safe without anybody doing anything

- Every PC has the switch **Allow control from a browser**. It is off until somebody turns it on at that PC.
- A browser never becomes a permanent device. Its access ends with the tab, and at the latest after an hour without a new yes.
- The PC takes only a fixed list of messages from it (`for_browsers` in `serve.rs`). None of them renames or removes devices, changes settings of NodeDesk or reaches the part for programs that run as administrator. But it has the mouse and the keyboard, so it can click whatever the person at the PC could click, NodeDesk's own window too.
- The PC shows a message when a browser connects, and **End connection** works as always.
- The page is a part of NodeDesk's website at GitHub, because the owner wants NodeDesk to depend on nobody new. So it shares its address with the other pages of the owner below `github.io`. It keeps nothing in the browser that they could read, but a harmful script in one of them could reach into an open page. Nothing of others may ever be loaded there.
- The page carries its rules for browsers itself: it loads no scripts of others except the one for signing in from Google, and it shows nothing inside another website.

**What stays.** Whoever controls the computer in front of you can see your screen and what you type, also your password at Google. The page has to say so before somebody signs in. And whoever could change the page could control PCs of people who use it, so it is published only from `main`, like the updates.

## What will not work in it

Windows keeps some keys for itself, such as Ctrl+Alt+Del, and the browser others, such as Ctrl+W. Some browsers hand most of them over in full screen. The lock screen and permission questions stay out of reach, as in the apps.

## Steps

1. **A trial on one PC, nothing public.** Done on 25 December 2026.
2. **The real page:** signing in, the list, the viewer, the temporary access, the switch, and tests for each rule above.
3. **The address and Google.** A folder on the website of NodeDesk, and a third client in the project at Google. The owner said yes to both on 2 January 2027.
4. **Try it** in the usual browsers on Windows, Mac, Android and iPhone, at home and over mobile data. Look for ways to get in without being asked.
5. **Publish it** as a preview, turned off, with the security and privacy pages brought up to date.

## What the trial showed

Time from a click to the changed picture, on one PC with Edge 131 and version 2.0.0-preview.8 of the app, which uses the same browser part. Both controlled the same pretended PC with a film of 1920 x 1080 at 60 pictures per second. The middle one of 15 to 40 clicks, and of every run where there was more than one.

| Connection | App | Browser, film | Browser, data |
| --- | --- | --- | --- |
| Perfect | 16 to 36 ms | 16 ms | 11 to 15 ms |
| Far away: 50 ms there and back | 66 ms | 67 ms | 64 ms |
| Mobile: 60 ms, 1 % lost, 15 Mbit/s | 189 and 212 ms | 101 and 133 ms | 404 ms |
| Weak: 80 ms, 3 % lost, 5 Mbit/s | 452 ms | 295 ms | 1275 ms |

- The limit was 50 ms more than the app. The film was never more than a few milliseconds behind it, and ahead of it when data gets lost. That is worth a look for the app, too.
- The test film does not get smaller on a slow connection, as the real picture does. So the last two lines compare the ways, and real delays there should be shorter.
- The real screen of the PC, encoded by its graphics card, was shown in both ways. Clicks were only tried on the pretended PC.
- For the app, delay and loss were only on the way to it, with the whole delay there. For the browser they were in both directions.

**Not tried:** two different devices, the way through a real router or over mobile data, other browsers than Edge, sound, signing in at Google, and hours of use. In the page, sound has to go as data or in another format, because the film connection of browsers does not take the one that NodeDesk uses.

The library for the new part on the PC is `str0m`. Its makers say that a connection between two devices without a server between them is less tested than its main use. The program of the trial is in `tools/browser-trial` on the owner's PC and is not published.

## What it costs

Nothing at the beginning: the page is a few files, and the picture goes directly. If many people need the forwarding server, it needs one of its own, see "Own servers" in [the handover](HANDOVER.md).

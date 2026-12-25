# Plan: control a PC from a browser

The owner asked for this plan on 25 December 2026. Nothing of it is built, and building it needs a yes.

## What it is for

You sit at a computer without NodeDesk. You open the address of NodeDesk, sign in with Google, choose a PC of your list and use it. Nothing is installed there and no code is typed. The PC that you control has NodeDesk, as always.

## How it works

1. **Signing in.** The page asks Google for the same permission as the apps and reads the same hidden list of devices. Google's yes lasts about an hour, then one more click is needed.
2. **Finding the PC.** `crates/link` also runs in a browser, but only by way of a forwarding server. That is enough to say hello and to agree on a better way. The page makes a key that lives only in the open tab, and enters it in the list with a time when it ends. So the PC checks a browser like every other device.
3. **The picture** goes directly between the PC and the browser, over the connection that browsers have built in for video calls. The PC needs a new part for this. The messages stay those of `crates/wire`.
4. **If the networks allow no direct way**, which studies see in 10 to 25 percent of connections, everything goes through the forwarding server. The free ones are limited, so the picture is worse then, and the page says why.
5. **The page itself** is mostly there. The viewer of the PC app (`pictures.ts`, `sound.ts`, `hands.ts`, `pointer.ts`, `Viewer.tsx`) already works with what browsers have. Only the way in and out is new.

## Safe without anybody doing anything

- Every PC has the switch **Allow control from a browser**. It is off until somebody turns it on at that PC.
- A browser never becomes a permanent device. Its access ends with the tab, and at the latest after an hour without a new yes.
- It cannot rename or remove devices, change settings of the PC or use the part for programs that run as administrator.
- The PC shows a message when a browser connects, and **End connection** works as always.
- The page has an address of its own, because all pages below `github.io` of one person share their storage. Its server forbids other websites to show the page inside theirs. It loads no scripts of others except the one for signing in from Google.

**What stays.** Whoever controls the computer in front of you can see your screen and what you type, also your password at Google. The page has to say so before somebody signs in. And whoever could change the page could control PCs of people who use it, so it is published only from `main`, like the updates.

## What will not work in it

Windows keeps some keys for itself, such as Ctrl+Alt+Del, and the browser others, such as Ctrl+W. Some browsers hand most of them over in full screen. The lock screen and permission questions stay out of reach, as in the apps.

## Steps

1. **A trial on one PC, nothing public.** The new part and a bare page on the same PC and in the same network. It answers the open question: is the delay close to that of the app? If it is more than 50 ms worse, stop and think again.
2. **The real page:** signing in, the list, the viewer, the temporary access, the switch, and tests for each rule above.
3. **The address and Google.** An address of its own, a server that can send the needed headers, and a third client in the project at Google. After the name is confirmed, so that this does not disturb the check. Needs a yes of the owner.
4. **Try it** in the usual browsers on Windows, Mac, Android and iPhone, at home and over mobile data. Look for ways to get in without being asked.
5. **Publish it** as a preview, turned off, with the security and privacy pages brought up to date.

## What it costs

Nothing at the beginning: the page is a few files, and the picture goes directly. If many people need the forwarding server, it needs one of its own, see "Own servers" in [the handover](HANDOVER.md).

# Handover

**28 December 2026 · version 2.0.0-preview.10 · test release, open to every Google account**

NodeDesk 2 is one app on the PC and one app on the phone, and people sign in to both with their Google account. Everything that version 1 needed around it is gone: other programs, a private network, services with administrator rights. Read [one app on each device](one-app.md) for the rules and the structure, and [testing](testing.md#results) for what was really tried.

## The goal

A person installs NodeDesk on all devices, signs in with the same Google account everywhere, and it works: the devices see, control and manage each other. Nobody reads or types a code. It should be as simple as the best-known programs of this kind: install, run, done. Nothing else is installed, and no other product's name is shown, ever. [`installer/names.mjs`](../installer/names.mjs) checks the second part.

The other goal is to use a PC by talking to it. [Voice control](voice.md) covers fixed English commands with a headset at the PC itself. The AI helper covers everything else from another device: the person says what they want, and an AI does it while they watch.

## State

- **Everybody with a Google account can sign in** since 24 December 2026. NodeDesk is registered and published with Google in the account of its owner. Google has not confirmed the name yet, so its page may show the address of the website instead. The first check found one thing: it did not know yet that the website belongs to the owner. That was proved in Search Console minutes before, and Google asks to wait 24 hours before the next try.
- The PC app with its setup file and the phone app are finished and work together. All of it was tried with a program that pretends to be Google. Then the owner used it with a real Google account on two laptops and an Android phone, and the basic things worked very well, sound included. Files, new in 2.0.0-preview.3, were tried with a simulated phone and a pretended PC only. [The results](testing.md#results) say what was tried and what was not.
- Version 2 is on `main` since 2.0.0-preview.3. This is also the first version that the workflow builds and publishes, so copies of version 2 update themselves from here on.
- The phone app has its permanent key since 2.0.0-preview.3. Whoever has 2.0.0-preview.2 on the phone has to remove it once. The setup file for Windows is not signed.
- After an hour of use, clicks did not arrive any more while the picture went on. Windows keeps all input away while a window of a program that runs as administrator is in front. Since 2.0.0-preview.4 NodeDesk steps in front by itself, so only such windows stay out of reach, see `crates/controls/src/front.rs`. Since 2.0.0-preview.6 somebody at the PC can turn on that they work too, with one approval of Windows. [The contract](one-app.md#contract-cratesadmin) says how, and [the security page](security.md#programs-that-run-as-administrator) what that costs. If clicks ever stop again, look into the log file of the controlled PC first: it says whether this was the reason.
- **The AI helper** is new in 2.0.0-preview.5. It runs on the PC that is controlled, in [`crates/helper`](../crates/helper/src/lib.rs), and asks Claude, GPT or Gemini (the last two since 2.0.0-preview.7) with a key that every person brings themselves. It is off until somebody turns it on there. [The contract](one-app.md#helper) says what it may and may not do. So far it was only tried with [a program that pretends to be the AI service](../crates/helper/examples/service.rs), never with a real AI.

- With a closed lid and no monitor, some laptops have no screen at all, and NodeDesk has nothing to show. The owner's laptop was in that state on 25 December 2026, and Windows did not let a program turn the built-in screen on again. On 27 December, after a restart of Windows, it had its screen with the lid closed. [The plan](virtual-screen.md) has what was tried. Its first way did not work, and each step needs a yes of the owner.

## Next steps, in this order

1. **The phone app.** The owner wants it to come first (27 December 2026): own gestures, a page for settings, the microphone of the phone for programs on the PC. [Here is the plan](phone-app.md). Its first step, the touch repairs, is in 2.0.0-preview.9. The second, the microphone, is in 2.0.0-preview.10 for PCs with a virtual microphone. The owner has to try it with Skydive and their own voice. Next is the page for settings, and it needs a yes.
2. **Try the helper with a real AI**, with each service that the owner has a key for. The owner enters a key of their own on a PC, step 13 of [the list](testing.md#try-it-with-real-devices). Nobody else gets to see that key. If something is odd, the log file of that PC says what the AI service answered, without any content. Then correct what the AI is told, [`prompt.txt`](../crates/helper/src/prompt.txt), and the estimates of the cost in [`HelperSettings.tsx`](../apps/desktop/src/pages/HelperSettings.tsx).
3. **Check what the documentation of OpenAI and Google leaves open**, with that first real try. Google shows no example of a conversation that is sent again as a whole, so `google.rs` puts `user_input` steps between the steps of the model. OpenAI shows `detail` for a picture that answers a call, but its reference does not list it. `whole.rs` leaves such extras away if the service objects.
4. **Get the name confirmed by Google.** Until then, people see the address of the website in place of the name when they sign in. The second try on 27 December 2026 was refused, because the proof covers only a part of the address. What is missing is one file in another repository of the owner, and that needs a yes: [these steps](releases.md#the-project-at-google). Also look at what happens when two devices sign in at the same moment.
5. **Try the rest with real devices and over mobile data.** [The list](testing.md#try-it-with-real-devices) takes about half an hour. Fix the first thing that needs an explanation.
6. **Publish version 2 for everybody.** [Some decisions](releases.md#still-to-decide-before-everybody-can-use-version-2) are open. The website already offers version 2 as a preview.
7. **The lock screen.** NodeDesk runs without administrator rights. So a phone cannot unlock Windows, answer permission questions, or connect after a restart before somebody signed in. The optional part for programs that run as administrator does not help here, because it runs for a person who is signed in. Programs of this kind solve it with a background service that one administrator approval installs. It should be optional, start with the lock screen, and leave permission questions out until somebody has thought about programs on the PC that would misuse it.
8. **Own servers for finding and forwarding.** The public ones are free, limited and without a promise. Everything about them is in [`crates/link`](../crates/link/src/lib.rs).
9. **A page that controls a PC from a browser.** The owner asked for a plan on 25 December 2026: [here it is](browser.md). The trial on one PC is done: a browser is as quick as the app. The next step is the real page, and it needs a yes first.
10. **A microphone for every PC.** Windows needs a virtual microphone for this. Where there is one already, NodeDesk uses it for the phone since 2.0.0-preview.10. Everywhere else it means a driver with a signature from Microsoft, see [the plan for the phone app](phone-app.md#the-microphone-and-skydive). Between two PCs, Windows Remote Desktop does it.
11. **iPhone and Mac.** `crates/link` and `crates/viewer` have nothing in them that belongs to Windows or Android.

## Version 1

The [published version 1.8](https://github.com/berkkarabacak/nodedesk/releases/tag/v1.8.0-preview.1) still works for the people who have it. Its support server is in [`services/relay`](../services/relay/) and [`deploy/relay`](../deploy/relay/), and [`website/public/relay.json`](../website/public/relay.json) tells it the address. Version 2 replaces it on a PC, but a streaming service that somebody turned on in version 1 stays installed. It can be removed under **Windows Settings → Apps**.

Open pull requests from that time (2, 3, 4, 11 and 13) are about parts that no longer exist. Number 28 adds automatic updates to version 1. Version 2 has its own.

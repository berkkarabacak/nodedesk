# A quick picture with the lid closed

**Built on 2 January 2027**, for version 2.25.0. When no screen of the PC is lit, NodeDesk makes one that is not really there. The owner asked for it, because the lids are closed most of the time.

## What it brings

Measured on the owner's laptop, lid closed, no monitor, a window that moves all the time:

| | Before | With the virtual screen |
| --- | --- | --- |
| Pictures a second | 13 | 60 |
| Ready to send after Windows drew it | | 8 ms |
| Until the screen is there | | 0.6 to 0.9 s, once |
| Size | of a monitor that was not there any more | 1920 x 1080, or the shape of the phone (since 2.26.0) |

## How it works

- **The driver** is [`driver/screen.cpp`](../driver/screen.cpp), written for NodeDesk. It runs outside the core of Windows, in a process of its own with few rights. It can do one thing: show Windows one screen with 60 or 120 pictures a second, and give every picture back at once. It takes one command, a size that the screen shall know as well (`ALSO`), and only from the system and administrators. NodeDesk reads the picture in the same way as from every other screen.
- **The screen is a device that the guard makes** ([`screen.rs`](../crates/guard/src/screen.rs)), the part for the lock screen. Windows lets only the system and administrators do that. The device lives exactly as long as the guard holds it, so nothing is left after a crash. The wanted size goes along as a property of the device.
- **NodeDesk decides** ([`lit.rs`](../crates/night/src/lit.rs)). Every second while somebody is connected it looks whether a real screen is lit: Windows waits for the next picture of a monitor, but it does not wait at all if the monitor is off. If none is lit, it asks the guard for the screen and makes it the only one. Whoever connects waits for that.
- **It goes away** as soon as the lid opens, a monitor is turned on or plugged in, or, if a monitor is there that was off, when the device leaves. Windows then arranges everything as before. A monitor gets six seconds to wake up before it counts as off. If the lid is closed and there is nothing else, the virtual screen stays, because otherwise Windows would have no screen at all.
- **After an update** of NodeDesk the guard keeps the screen for a minute, until the new NodeDesk asks for it.
- **While nobody is signed in** the guard makes the screen itself, if there is none.
- **It takes the shape of a phone** that is connected ([how](one-app.md#what-people-see)). Windows asks a screen for its sizes only when it is plugged in. So for a new size the driver pulls its screen out and plugs it in again at once. That takes about half a second. It keeps the last eight sizes, so turning the phone is quick. When the phone leaves, the screen is 1920 x 1080 again.
- **If the lid is open**, it never comes.
- **If the guard is off**, or the driver could not be set up, everything is as before. The log says why.

## The signature

Windows takes a driver only if somebody has signed it whom the PC trusts. Nobody outside NodeDesk has to do that ([`driver.rs`](../crates/guard/src/driver.rs)). When the guard is turned on, it makes a certificate for this PC alone, signs the driver with it once and forgets the key. The key was only ever in memory. So nothing else can be signed with it, and the certificate, which Windows then trusts, is no use to anybody. It is no authority for other certificates and only good for programs. Secure Boot stays on, and there is no test mode. Turning the guard off or uninstalling NodeDesk removes the screen, the driver and the certificate.

The newest Windows 11 took it on the owner's laptop (build 26300, Secure Boot on). It should work from Windows 10 1903 on. That is not tried. A Windows that only starts programs it knows (Smart App Control) may refuse it.

## Building the driver

The finished files are in `driver/built`, and the guard has them inside. So nobody needs the driver kit to build NodeDesk. After a change of `driver/screen.cpp`:

1. Raise the version in `driver/nodedesk-screen.inf`.
2. Get three packages of Microsoft from nuget.org and unpack each one below the same folder: `Microsoft.Windows.WDK.x64`, `Microsoft.Windows.SDK.CPP` and `Microsoft.Windows.SDK.CPP.x64`.
3. `powershell -File driver/build.ps1 -Kit <folder> -Destination driver/built`

A test of the guard fails if the files and the source do not belong together.

## Not tried yet

- Opening the lid while a device is connected, and a monitor that is turned on meanwhile. The rules for it have tests. Opening the lid without a device worked on 2 January 2027: the virtual screen was gone after a few seconds.
- Other PCs, Windows 10, and the sign-in screen after a restart.
- The exact shape with a real phone in the hand. It was tried with sizes of real phones on the owner's laptop, and with a simulated phone.

# What was tried before

## The problem

With a closed lid and no monitor, some laptops have no screen at all, and NodeDesk has nothing to show. The owner's laptop is one of them. Windows did not let a program turn the built-in screen on again. So Windows needs a screen that is not really there.

**It is also slow without a lit monitor.** On 1 January 2027 the lid was closed and the monitor was off, but still in the list of Windows. Windows then drew the desktop only 13 times a second, whatever moved. Before, with the lid closed and the monitor on, it was about 30. No remote program can show more than Windows draws. Staying awake, a mouse without movement, a finer timer and `DCompositionBoostCompositorClock` changed nothing. A virtual screen gives Windows a clock of 60 again.

## Ways to get one

| Way | Installs | Costs | Works on | Verdict |
| --- | --- | --- | --- | --- |
| A. Ask the graphics driver that is already there | Nothing | Nothing | PCs with Intel graphics and a free monitor connection on it | Did not work in the trial |
| B. A small driver of our own, signed by a foundation for open source | A driver, one approval by an administrator | Nothing, if the foundation accepts NodeDesk | All PCs | Only if F fails, depends on others |
| C. The same driver, signed through Microsoft | The same | A special certificate, price not looked up | All PCs | Only if B is refused |
| D. Pass on a finished open-source driver as it is | The same | Nothing | All PCs | No, see below |
| F. A small driver of our own, signed on each PC by NodeDesk itself | A driver, and a certificate that only fits this driver | Nothing | The newest Windows takes it | **Built** |
| E. A small plug that pretends to be a monitor | Nothing | A little, price not looked up | PCs with a free monitor connection | Should help until then, not tried |

**A.** The control library of Intel, `ControlLib.dll`, comes with the graphics driver and is on the owner's laptop. Its function `ctlEdidManagement` can "make an output always connected", also without a monitor. Then Windows should behave as with a real monitor, and that already works with a closed lid. Intel names HDMI and ordinary DisplayPort connections for it. [Its description](https://github.com/intel/drivers.gpu.control-library/blob/master/include/igcl_api.h) does not say which graphics chips can do it or whether it needs an administrator.

**B.** Windows has a kind of driver for this that runs [entirely outside the core of Windows](https://learn.microsoft.com/en-us/windows-hardware/drivers/display/indirect-display-driver-model-overview). The [SignPath Foundation](https://signpath.org/terms) signs open-source programs for free, and the most used finished driver of this kind says that it is signed that way. The same signature could cover the setup file of NodeDesk, which has none today. The conditions:

- every release is approved by hand, and the account is protected with a second factor,
- the home page gets a section about signing that names the foundation, and Windows shows the foundation as the publisher,
- no programs that get around protections. The terms do not mention remote control, so NodeDesk may be refused.

**C.** Microsoft wants [an extended certificate and a registration](https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/code-signing-attestation). It calls the simpler of its two signatures one for testing.

**D.** The best finished driver has a free licence (MIT) and is looked after. But its source lets every program on the PC send it commands, among them to restart it or to change the number of screens. That is not safe enough. Parts of it can be a start for B.

**F.** The driver runs outside the core of Windows, so the strict rule for drivers in the core does not apply to it. Other drivers of this kind are installed with a certificate that [nobody outside has signed](https://github.com/MolotovCherry/virtual-display-rs). Such a certificate is a danger if somebody has its key, because the PC then trusts everything that is signed with it. So the setup makes a new one on each PC, signs the driver once and destroys the key at once. A tool for USB drivers [does the same](https://github.com/pbatard/libwdi/wiki/Certification-Practice-Statement). Nothing else can ever be signed with it. Secure Boot stays on, and there is no test mode. To build the driver, the driver kit of Microsoft is needed on the PC of the developer.

## Why Windows draws so seldom

Measured on 2 January 2027, lid closed, a monitor connected but switched off:

- The screen has no rhythm at all: waiting for its next picture (`WaitForVBlank`) returns at once, more than a million times a second. The clock of the desktop answers that the screen is hidden (`0xC01E0006`).
- Windows then draws after a pause of its own, about 75 ms: 13 times a second. `grab` gets 12.8 to 13.2 pictures a second of a window that moves all the time.
- Setting the same size again, or another rate, changes nothing. Waking the display does not either.
- From the phone at that time: a new picture left 54 to 60 ms after a click and was shown after 150 ms, with a trip of 20 ms.

## What the trial showed

- **The graphics driver refuses.** `ctlEdidManagement` is there, but it answered every call with a general failure of the driver (`0x40000017`): reading on all 16 outputs, also on the active built-in screen, and "always connected" on the four outputs that were tried. Two of those had had a real monitor before. Nothing changed on the laptop, so there was nothing to undo.
- **Why** is not known. The driver of the laptop is from March 2023 (31.0.101.4255). A newer one or the rights of an administrator might change the answer. Both need a yes. The library has an error of its own for missing rights and did not use it, so an old driver is more likely.
- **A closed lid alone does not take the screen away.** During the trial the lid was closed and no monitor was connected, and the built-in screen was active all the same. NodeDesk had shown it on a phone minutes before. Windows had been started again that day. On 25 December there was no screen in the same situation. Perhaps it goes away when a monitor is unplugged while the lid is closed. If that is so, it may be enough to keep Windows from turning it off, and no virtual screen is needed.

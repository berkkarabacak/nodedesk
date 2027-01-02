# Plan: a picture with the lid closed

**Open again since 2 January 2027.** It was dropped for a few hours, because a signature of an outside group seemed to be needed. Then the owner asked for it: the lids are closed most of the time, and the picture must be quick then. Way F below needs nobody outside. It is not tried yet.

The owner asked for this plan on 25 December 2026. Step 1, the trial, was done on 27 December and did not work on the owner's laptop, see [below](#what-the-trial-showed). Nothing is built.

## The problem

With a closed lid and no monitor, some laptops have no screen at all, and NodeDesk has nothing to show. The owner's laptop is one of them. Windows did not let a program turn the built-in screen on again. So Windows needs a screen that is not really there.

**It is also slow without a lit monitor.** On 1 January 2027 the lid was closed and the monitor was off, but still in the list of Windows. Windows then drew the desktop only 13 times a second, whatever moved. Before, with the lid closed and the monitor on, it was about 30. No remote program can show more than Windows draws. Staying awake, a mouse without movement, a finer timer and `DCompositionBoostCompositorClock` changed nothing. A virtual screen should give Windows a clock of 60 again. That is not tried.

## Ways to get one

| Way | Installs | Costs | Works on | Verdict |
| --- | --- | --- | --- | --- |
| A. Ask the graphics driver that is already there | Nothing | Nothing | PCs with Intel graphics and a free monitor connection on it | Did not work in the trial |
| B. A small driver of our own, signed by a foundation for open source | A driver, one approval by an administrator | Nothing, if the foundation accepts NodeDesk | All PCs | Only if F fails, depends on others |
| C. The same driver, signed through Microsoft | The same | A special certificate, price not looked up | All PCs | Only if B is refused |
| D. Pass on a finished open-source driver as it is | The same | Nothing | All PCs | No, see below |
| F. A small driver of our own, signed on each PC by NodeDesk itself | A driver, and a certificate that only fits this driver | Nothing | Not known for the newest Windows, to be tried | **Next** |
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

## Safe without anybody doing anything

- The screen exists only while a device is connected, the lid is closed and Windows has no other screen. It goes away with the connection, when the lid opens or when a monitor is connected.
- Way A stays in the graphics driver over a restart. So NodeDesk undoes it when it starts, when it ends and when it is removed, and touches only a connection that it changed itself.
- The driver of way B can add and remove one screen, nothing else. Only NodeDesk of the signed-in person may ask it to, and the screen goes away when NodeDesk ends. The driver is optional and is removed together with NodeDesk.
- No protection of Windows is lowered: no test mode, and no certificate that the PC then trusts for everything.

## Steps

1. **A trial of way A on the owner's laptop.** Done on 27 December 2026, it did not work.
2. **Find out when the built-in screen goes away**, with the owner at the laptop: unplug a monitor while the lid is closed, and look. This installs nothing and may make the rest unnecessary.
3. **Ask the foundation** whether it signs NodeDesk and such a driver. This needs an account and the section on the home page, so a yes of the owner.
4. **Build the small driver**, try it on a PC where nothing can break, look for ways to misuse it, and publish it turned off.

## Not known yet

- Whether way A works with a newer graphics driver, and on how many PCs. Other makers of graphics chips may have something similar. That was not looked up.
- Whether Windows installs a driver with the signature of the foundation on every PC after one approval.

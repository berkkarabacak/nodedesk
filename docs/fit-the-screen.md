# Study: the screen of the PC fits the phone

The owner asked on 1 January 2027 whether the desktop of the PC can take the size and the shape of the device that controls it, with text that stays readable, and go back to how it was at the end ([issue 86](https://github.com/berkkarabacak/nodedesk/issues/86)). This page has the answer. The first part, without a driver, is in 2.18.0: [what it does](one-app.md#what-people-see) and [`fit.rs`](../crates/controls/src/fit.rs). The virtual screen is there since 2.25.0, for a PC on which no screen is lit. Since 2.26.0 it takes the exact shape of the phone.

## In short

| Wish | With what Windows already has | With a virtual screen of our own |
| --- | --- | --- |
| Follow connecting, turning, folding | Yes, to the nearest size that the monitor knows | Yes, to any size |
| No black bars | Fewer, but not gone | Gone |
| Size of text and icons | Yes | Yes |
| Change both by hand | Yes | Yes |
| Back as it was | Yes | Yes, the real screen is not touched |
| Something to install | Nothing | A small driver that comes with NodeDesk, one approval by an administrator |

So most of it works without a driver. Only the exact shape needs one.

## How much of the phone's screen is used

On the owner's laptop with a monitor of 3840 x 2160:

| Phone | Today | Nearest size | Virtual screen |
| --- | --- | --- | --- |
| Foldable phone, open (2184 x 1968) | 62 % | 83 % (1920 x 1440), or 89 % with the blurred 1280 x 1024 | 100 % |
| Phone on its side (2712 x 1220) | 80 % | 80 % | 100 % |
| Phone upright (1220 x 2712) | 25 % | 80 % (1440 x 2560, turned) | 100 % |

Nearest sizes come from the list of the monitor, so another PC gives other numbers. The owner's PC has 19 sizes and accepts them turned upright too. It refuses every size that is not in the list. The phone's own bars and cut-outs are not counted.

## What Windows allows

- **Resolution.** [`ChangeDisplaySettingsEx`](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-changedisplaysettingsexw) changes size and direction at once, for sizes of the list. A change that is not saved is undone by asking for the saved one. It needs no administrator.
- **Sizes outside the list.** The makers of graphics cards have functions of their own for that. People report that NVIDIA's [only works after the same size was added by hand](https://forums.developer.nvidia.com/t/nvapi-disp-trycustomdisplay-works-only-after-custom-resolution-added-in-nvidia-control-panel/368658), and Intel says that built-in screens [cannot do it at all](https://www.intel.com/content/www/us/en/support/articles/000098340/graphics.html). Not a base to build on.
- **Scaling.** Windows has no official function to change it. The one that its own settings page uses has been [worked out by others](https://github.com/imniko/SetDPI/blob/master/DpiHelper.h). Reading with it works on the owner's PC: 175 percent now, 150 recommended, 350 at most. Microsoft may change it, so NodeDesk has to check each time and leave the scaling alone if the answer looks wrong. It should count at once without signing out, but some older programs stay blurred until they are started again. That was not tried.

## Which scaling

The phone knows its real size and how dense its dots are. An 8-inch screen with 2184 x 1968 has about 367 dots per inch, a monitor at 100 percent has 96. A phone is held about half as far away as a monitor, so half the difference is right:

`scaling = dots per inch / 96 x 0.55`, then the nearest step of Windows.

| Screen | By this formula | Room that is left |
| --- | --- | --- |
| Foldable phone, open | 200 % (210) | 1092 x 984 |
| Phone, 6.7 inches | 250 % (255) | 1085 x 488 |

The second row shows the limit: many windows need a height of about 600. So the shorter side should keep at least 600, and the phone gets 200 percent (1356 x 610). The factor and the limit are a first guess, only a person with the phone in the hand can judge them.

## A virtual screen

It is built, for [the picture with the lid closed](virtual-screen.md), and it takes the exact shape of the phone since 2.26.0, by itself. What is missing is a switch for a PC whose own screen is lit.

| Phone | Size of the screen | Scaling | Room that is left |
| --- | --- | --- | --- |
| On its side (2712 x 1220) | 2000 x 900 | 150 % | 1333 x 600 |
| Upright (1220 x 2712) | 900 x 2000 | 150 % | 600 x 1333 |
| Foldable phone, open (2184 x 1968) | 1558 x 1404 | 150 % | 1039 x 936 |

Measured on the owner's laptop, lid closed: a new size takes about half a second the first time, and then the change takes 0.1 to 0.2 seconds, for the foldable phone 0.8. The first picture comes 1 to 1.9 seconds later, because Windows needs longer than usual to open a screen that has just changed. So the phone says its shape in its greeting, and the PC opens the screen only once.

Windows has a kind of driver for this that runs [outside the core of Windows](https://learn.microsoft.com/en-us/windows-hardware/drivers/display/indirect-display-driver-model-overview) and tells Windows itself which sizes its screen has. Its function for [changing the list while it runs](https://learn.microsoft.com/en-us/windows-hardware/drivers/ddi/iddcx/nf-iddcx-iddcxmonitorupdatemodes) did not add a size in the trial. Pulling the screen out and plugging it in again with a longer list works, and it stays the same screen for Windows.

While a phone is connected, the virtual screen would be the only one, and the real one goes dark. Otherwise windows could open where the phone does not see them.

## Speed

- **The change itself.** The PC has to open its screen again. That takes 0.5 to 0.8 seconds on the owner's PC (eight openings in its log on 31 December 2026), plus the time Windows takes for the change, which was not measured. The picture stands still meanwhile. So NodeDesk should wait until the phone has been still for about a second.
- **Afterwards** it gets easier, not harder. 2184 x 1968 has about half the dots of 3840 x 2160, and nothing has to be made smaller. Today 3840 x 2160 is sent as 1920 x 1080, which makes small text blurred.
- **One limit counts.** The automatic quality sends at most 1920 dots in width. So the PC chooses no larger size by itself, because text that is made smaller on the way gets blurred. A virtual screen with each dot of a foldable phone would have to allow 2184.

## What has to be decided well

- **Windows move.** After each change of size Windows arranges the open windows anew, and they do not always go back to their places. That is the biggest price, so it needs a switch, and it must never happen because of a short turn of the phone.
- **Somebody sits at the PC.** The change is seen there too. If the PC is being used, NodeDesk should ask first or leave it.
- **Several devices on one PC.** Only one can decide. The one that came first keeps the choice, the others see its shape.
- **Going back.** NodeDesk writes down size, direction and scaling before the first change. It puts them back when the last device leaves, when NodeDesk ends, and at the next start after a crash. The microphone already works this way.
- **After a short break** of the connection it should wait about a minute before it goes back, so that nothing jumps twice.

## What the trials on a real PC showed

On the owner's laptop, 1 January 2027:

- **The size and the scaling change at once**, in 0.1 seconds, and 0.35 seconds when the screen is turned. A connected device had its picture again 0.8 to 1.2 seconds later.
- **The way back can be missing.** Windows went on showing 3840 x 2160 for a monitor that was not connected any more. Any change ended at 1024 x 768 then, and the size from before could not be made again. It was not in the list any more, and what Windows had saved was 1024 x 768 all the time. So NodeDesk asks first whether Windows could make the present size again, and changes nothing if not. It goes back to the size that it has noted, never to "the saved one".
- **Scaling has a trap.** Windows remembers the wanted step even if the present size does not allow that much, so the answer can say more than the most. Read as nonsense, the text would have stayed large at the end.
- **Windows come back** if they are put back twice: some choose another size once more when the size of text changes. Of five, only a small one that places itself did not.

## Proposal

1. **Without a driver, for all PCs.** "Fit to this phone" in the menu: nearest size, turned with the phone, scaling by the formula, both to be changed by hand, everything back at the end. No cost, nothing to install. First a trial on one PC: does the scaling change at once, how long does it take, and do the windows come back.
2. **The exact shape**, with the [virtual screen](virtual-screen.md). Done in 2.26.0 for a PC on which no screen is lit. For the others the real screen would have to go dark, and that needs a choice by the person.

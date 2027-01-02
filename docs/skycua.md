# SkyCUA for the AI helper

[SkyCUA](https://github.com/Accio-org/SkyCUA) is an AI by Accio that was made for using a computer. It looks at the screen and clicks at once, and thinks longer only when it is unsure. It is free and open (Apache 2.0), but no company offers it ready to use, and it needs a graphics card with about 64 GB of memory. So you rent a computer for it, by the second, and it is off when you do not use it. This guide sets that up at [Modal](https://modal.com).

If you only want the helper to work, take one of the other services in its settings: a key from there is enough, and they need no time to start. SkyCUA is for longer sessions where speed counts.

## What it costs

Modal gives every account 30 US dollars a month for nothing. It still wants a payment card. These are its prices from January 2027.

| | US dollars |
| --- | --- |
| One hour while it is on | about 3.80 |
| One start, about five minutes | about 0.30 |
| The three minutes until it turns itself off | about 0.20 |
| While it is off | 0 |
| A month with 10 sessions of half an hour | about 24, so nothing with the 30 that are free |
| A month with one hour every day | about 130 |

The free 30 dollars are enough for nearly eight hours a month, starts included. After each task the helper says about how much it was.

## Set it up

You do this once, on a Windows PC. It takes up to an hour, and nearly all of it is waiting.

1. Open **PowerShell** from the Start menu, paste this line and press Enter:

   ```powershell
   irm https://raw.githubusercontent.com/berkkarabacak/nodedesk/main/deploy/skycua/setup.ps1 | iex
   ```

2. Your browser opens twice. First sign in at Modal, or make an account there. Then add a card if Modal wants one, and set the **spend limit** to 0 dollars, or as low as it goes. Modal then stops the computer when the free dollars of the month are used up. Go back to PowerShell and press Enter.
3. Wait. The setup brings the AI to Modal, makes a key, starts the AI once, and sees that nobody gets in without the key. This probably costs about a dollar of the free ones. At the end it copies one line with the address and the key.
4. In NodeDesk, on the PC that the helper should use, go to **Settings → AI helper**, choose **SkyCUA**, paste the line and choose **Turn on the helper**.

The line is a key. Whoever has it can use the computer that you pay for, so give it to nobody. If something stops the setup, run it again: what is done already stays, and so does the key.

## Use it

Write or say what you want, as with every other AI. If the computer is off, the helper says so, and it takes about five minutes until the first step. It turns itself off three minutes after the last one. If you answer later than that, it has to start again.

**It asks more often than the others.** They are told to ask you before something important. SkyCUA just clicks, also if a note on the screen talks it into deleting something. So NodeDesk looks at every step itself, before it happens, and asks Windows what is at that place:

- **Free** are moving, scrolling, clicking into a field, typing there, opening a menu, changing tabs, a link to another page, buttons like Back and Refresh, and Enter in a browser where it only looks for something or opens a page.
- **You are asked** before every other button, a double-click, dragging, Enter anywhere else, most shortcuts, everything that goes into a window for commands, everything whose name sounds like deleting, buying, sending or agreeing, and wherever Windows does not say what is there. The question has the words that are on the button. Only a clear yes counts, and only if the same button is still there.
- **Never** it types into a field for a password.

This does not make it safe. Close what it must not see or touch, and watch it. [What to think of](security.md#the-ai-helper)

## Turn it off for good

- **Remove key** in the settings of the helper deletes the line from the PC. Nothing starts the computer any more.
- On [modal.com/apps](https://modal.com/apps), stop **nodedesk-skycua**. Under **Storage**, delete the two volumes whose names begin with it. In the settings of Modal, under **Proxy auth tokens**, delete **NodeDesk**.
- The setup left one folder on the PC where you ran it: `%LOCALAPPDATA%\NodeDesk-SkyCUA`. It has your sign-in to Modal and the key. You can delete it at any time.

## On a computer of your own

SkyCUA's [own guide](https://github.com/Accio-org/SkyCUA#readme) says how to start it on Linux. NodeDesk takes `http://127.0.0.1:8000` if it is on the same PC. From anywhere else it takes only `https://address#key`, because the pictures of your screen go there, and because SkyCUA itself lets everybody in. So something in front of it has to encrypt and to check `Authorization: Bearer key`.

## How it works

- [`skycua.rs`](../crates/helper/src/skycua.rs) speaks its language: `POST /v1/cua/act` with the task, the newest picture and two earlier ones, and the steps so far. Back comes one step. `GET /readyz` says whether it is awake, and wakes it.
- [`guard.rs`](../crates/helper/src/guard.rs) decides what is free, and [`thing.rs`](../crates/controls/src/thing.rs) asks Windows what is at a place. Whenever they do not know, you are asked.
- [`deploy/skycua`](../deploy/skycua) has the setup. `skycua_modal.py` says which computer, and holds SkyCUA and its model at the exact versions that NodeDesk was written for. `setup.py` does the steps above, and `setup.ps1` gets what this needs, without changing the PC.
- Nobody gets to the computer without the key. Modal looks at it before it passes anything on. It says that it [does not store](https://modal.com/docs/guide/security) what goes to such a computer.

## What was tried, and what was not

On 2 January 2027:

- **Tried:** the whole helper with a pretended SkyCUA that checks every question like the real one: steps, waiting for the start, questions before risky steps, what counts as a yes, pause and Stop. The setup with Modal's own program and [a pretended Modal](../deploy/skycua/test_setup.py), from the sign-in to the line with the key.
- **Done for real, on one Windows PC:** the whole setup. Signing in at Modal, bringing the AI there, the key, and the first start: the real SkyCUA woke up, and Modal turned away whoever had no key.
- **Not tried yet:** NodeDesk with the real SkyCUA, the real time and price of a start, and the questions to Windows on a real PC.

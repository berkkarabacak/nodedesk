# Connections

NodeDesk needs an internet connection on both devices. There is nothing to set up: no router setting, no firewall rule. If Windows asks whether NodeDesk may use networks, both answers work. Allowing it makes a direct connection more likely.

## How two devices reach each other

1. Every device has a permanent id. Your devices know the ids of each other from the list in your Google account. A public directory on the internet knows the current address for that id.
2. Both devices try to reach each other directly, first in the same Wi-Fi, then through their routers. This works in most networks.
3. If no direct path is possible, for example in some company or mobile networks, a public forwarding server passes the encrypted data on. This is slower.
4. A connection that started through the server moves to the direct path as soon as one works. NodeDesk keeps looking for one the whole time. It also moves when the phone changes from Wi-Fi to mobile data.

There are forwarding servers in Europe, America and Asia. NodeDesk measures how long each takes to answer and stays with a near one, because everything that is forwarded goes there and back. If that one does not answer, it takes another. The code is in [`near.rs`](../crates/link/src/near.rs).

The directory and the forwarding servers are public ones that another company runs free of charge. They are meant for trying things out, limit how much they pass on, and promise no availability. The code that uses them is [`crates/link`](../crates/link/src/lib.rs). It can be pointed at own servers later without changing anything else.

### The time on the way

How long a packet needs there and back decides most of the time from a click to the picture. Measured on a real PC on 2 January 2027 and in its log of four days:

| Way | There and back |
| --- | --- |
| From the PC to its router | 1 to 2 ms |
| To other devices in the same Wi-Fi | 3 to 6 ms |
| NodeDesk between two laptops, the best evenings | 9 to 16 ms |
| NodeDesk between two laptops in different networks, direct | 42 to 91 ms |
| NodeDesk through the server | 100 to 250 ms |

So the slow connections of that day were slow because the other laptop was in another network, and not because of the Wi-Fi at home. Nothing in NodeDesk can make that way shorter. It can only find the direct one sooner: on that evening it took 396 seconds.

A Wi-Fi card that sleeps between two packets can add time as well. That was the first guess, and it was not seen on the devices that could be measured. Since 2.27.0 both sides keep their Wi-Fi awake while somebody is connected:

- **Windows:** the mode for live pictures of `wlanapi.h`, in [`quick.rs`](../crates/controls/src/quick.rs). It needs no administrator and ends with the last program that asked for it. The same file asks for precise timers, because Windows otherwise makes 16 ms out of each short wait, and a large picture leaves in several parts with such waits in between.
- **Android:** a lock for a quick Wi-Fi, in [`QuickWifi.kt`](../apps/android/app/src/main/kotlin/dev/nodedesk/app/QuickWifi.kt), from Android 10. Android only follows it while the app is in front and the screen is on.

In the log of the PC, **Trip 22 ms (3 to 48)** is the way there and back at that moment, and the shortest and the longest since the line before. Far apart means that something still sleeps or that the Wi-Fi is busy.

### Is my connection direct?

On a PC, press the three dots over the picture. On the phone, open the menu of the toolbar. The last line says it. Two devices in the same Wi-Fi should be connected directly. If they are not, one of these is the usual reason:

- **A VPN is on at one of the two devices,** often one of a company. Many of them send everything through the company or shut out the network at home. NodeDesk says so if it sees one. End the VPN while you use NodeDesk, if you may.
- **The Wi-Fi keeps its devices apart.** Guest networks do that on purpose.
- **A security program or a firewall** on one of the two lets nothing in that it did not ask for.

## When it does not connect

| What you see | What to check |
| --- | --- |
| The PC is not in the list | Is NodeDesk signed in there with the same Google account? The PC shows the address of the account on its main page, the phone under **About NodeDesk**. A new device is in the list after about 15 seconds. |
| **Offline** next to a PC | The same as in the next line. |
| **… does not answer** | Is the PC on, awake and online? Is NodeDesk running there, with its icon next to the clock? After a restart somebody has to sign in to Windows once. |
| **… is locked or Windows asks for permission** | NodeDesk cannot use the lock screen or permission questions. Somebody at the PC has to continue. |
| **… does not know this phone** | Check that both are signed in with the same Google account. If the PC was offline for a long time, wait a minute. |
| **Google asks you to sign in again** | Google ends a sign-in when nobody used NodeDesk for half a year, or when you took the permission back. Choose **Sign in with Google**. |
| **Signing in did not work** | Google may be busy. Try again after a minute. If you use an account of your company or school, its administrator may have to allow NodeDesk. |
| **Connections are turned off** | Turn on **Allow connections to this PC** in NodeDesk there. |
| It ends by itself and comes back after some seconds | The log file of the PC says why, in `%LOCALAPPDATA%\dev.nodedesk.app\logs`. **Nothing was heard any more** means that the network of one of the two was gone for a moment. |
| The picture is slow or blurred | Choose **Quality → Save data** in the toolbar of the phone, or **Less data** in place of **Automatic quality** at the top on a PC. A better network helps more. NodeDesk lowers the quality before it lets pictures pile up. |

## Keeping a laptop reachable

- **Plug it in.** On battery, Windows puts the laptop to sleep as usual.
- **Closed lid.** Windows normally sleeps when the lid closes. NodeDesk shows a hint with a button that changes this for the time it is plugged in. To undo it, open Control Panel, then Power Options, then "Choose what closing the lid does".
- **Open lid.** Many laptops lock themselves when the screen goes off, and then a phone cannot use them. Close the lid, or choose **Never** for "If you've been away, when should Windows require you to sign in again?" in the settings of Windows under Accounts, Sign-in options.
- **Sign in once after a restart.** NodeDesk starts with Windows, but only after the sign-in.
- **Closed lid without a monitor.** Some laptops then have no screen at all, and NodeDesk says that there is nothing to show. Open the lid or connect a monitor, and the picture comes by itself.
- **Try it before you leave.** Close the lid, wait five minutes, turn off Wi-Fi on the phone and connect over mobile data.

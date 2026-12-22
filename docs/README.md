# NodeDesk documentation

New to the project? Start with the [engineering handover](HANDOVER.md) for the current Windows release, open work and first test assignment.

## Using NodeDesk

- [Download and set up Windows](https://berkkarabacak.github.io/nodedesk/#setup)
- [Control Windows by voice](voice.md)
- [Test a native Windows connection](testing.md#native-windows-remote-desktop-check)
- [Verify a laptop before leaving it unattended](testing.md#two-pc-check)
- [Share clipboard text or use a microphone on a remote PC](../README.md#use-windows-remote-desktop)
- [Give or receive one-time help](internet-support.md)
- [Troubleshoot a connection](networking.md)
- [Manage trusted clients and remove access](security.md)
- [Host a support relay on Debian or Ubuntu](../deploy/relay/README.md)

## Building and maintaining NodeDesk

| Guide | What it covers |
| --- | --- |
| [Development](development.md) | Prerequisites, local runs, tests and builds |
| [Architecture](architecture.md) | How the desktop app, streaming tools and relay fit together |
| [Windows installer](../installer/windows/README.md) | Packaging the one-file EXE and checking a clean install |
| [Testing](testing.md) | Automated coverage, physical test plan and limitations |
| [Releases](releases.md) | Branches, workflows, publishing and rollback |
| [Website](../website/README.md) | Editing and deploying the download page |
| [Upstream](upstream.md) | Dependencies, source attribution and licensing |

## Decisions and history

[ADR 0001](adr/0001-technology-stack.md) records the technology choice. The early [agent](design/agent.md), [discovery](design/discovery.md), [file transfer](design/file-transfer.md), [monitoring](design/monitoring.md), [networking](design/networking.md) and [streaming](design/streaming.md) proposals are kept for historical context. The guides above describe the current implementation.

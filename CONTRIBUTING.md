# Contributing to NodeDesk

Welcome! NodeDesk aims to be a genuine community open-source project, and
contributions of all kinds are valued: code, docs, design, testing on real
hardware, and thoughtful issue reports.

## Ground rules

1. Read the [Code of Conduct](CODE_OF_CONDUCT.md).
2. Read [docs/one-app.md](docs/one-app.md) before you change anything people see
   or anything that two parts share. Its first rule: a person installs NodeDesk
   and nothing else, and never reads the name of another product.
3. Priority order when trade-offs appear:
   **stability → security → simplicity → performance → features.**
4. Keep `main` buildable. Every PR passes CI.

## Ways to start

- [`good first issue`](https://github.com/berkkarabacak/nodedesk/labels/good%20first%20issue)
  — curated, small, well-described tasks
- [Report bugs](https://github.com/berkkarabacak/nodedesk/issues/new/choose) with the app version and steps to reproduce. Remove personal data first.
- Feature ideas: open a Discussion first for anything beyond a small change
- Hardware compatibility reports (NVIDIA / AMD / Intel, headless, HiDPI) are
  extremely valuable even without code

## Development workflow

```bash
git clone https://github.com/berkkarabacak/nodedesk.git
cd nodedesk/apps/desktop
npm ci
npm run dev
```

See [docs/development.md](docs/development.md) for the full setup.

## Pull requests

Use [the testing checklist](docs/testing.md) to distinguish automated checks from physical device results. The [release guide](docs/releases.md) covers preview builds and publishing.

- Small and focused; one logical change per PR
- Fill out the PR template
- Architectural changes need an ADR in `docs/adr/`
- UI text must pass the jargon test: would a non-technical user understand it?

## Included software

New libraries need a licence that fits GPL-3.0. See
[docs/upstream.md](docs/upstream.md). If your change fixes something in a library,
propose it there first.

# Birlinn

*One codebase. Every shore.*

Birlinn is a proposed cross-platform application framework for Rust, built on
[Rune UI](https://github.com/jtwebman/rune). The goal is to share application
logic across phones, desktops, the web, and TVs while giving each device a UI
that fits how people use it.

**Status — planning.** This repository contains the [design and implementation
plan](plan.md). There is no installable SDK or CLI yet.

## What building an app should feel like

Imagine a photo journal. On a phone, you can take a photo and write a caption.
On a laptop, you can import a file and edit the caption with the keyboard.
On a TV, you can browse the journal with a remote. All three share the same
journal entries, validation rules, and storage contract.

The TV build can leave out the camera plugin, its native bindings, and its
permission declarations. A phone with a camera can still have permission
denied. Birlinn will make that distinction explicit.

## Design principles

- **Keep the boundaries clear.** Rune views display state and send actions.
  Business rules stay in ordinary Rust that can be tested without a window or device.
- **Build only what the app uses.** Select plugins per target. Report why each
  dependency and platform permission is present in the final build.
- **Give everyone the same extension API.** Official packages, community plugins,
  and private app modules use the same versioned contracts and lifecycle hooks.
- **Keep dependencies maintainable.** Developers can inspect, patch, test, and
  pin a plugin locally while an upstream fix is pending.
- **Make behavior easy to verify.** Deterministic input, UI trees, screenshots,
  and device tests should let people and coding agents check the same results.

## First milestone

Build one journal workflow on Android and Windows. Show that both targets run
the same business logic, that a camera-free build excludes the camera integration,
and that an app can replace a provider without changing the framework.
Investigate iOS text input and accessibility alongside that work.

See the [roadmap and acceptance criteria](plan.md#roadmap) for the other targets
and the proposed approach to updates.

## Contributing

[Issues are welcome](https://github.com/jtwebman/birlinn/issues). Please hold
off on pull requests while the framework is in early development. We plan to
start accepting them closer to release. See [contributors.md](contributors.md)
for ways to help shape Birlinn today.

## License

[MIT](LICENSE) © 2026 JT Turner

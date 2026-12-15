# Contributing to Birlinn

**Feel free to [open an issue](https://github.com/jtwebman/birlinn/issues).**
We welcome questions, bug reports, feature ideas, and feedback on the
[design plan](plan.md).

**Please hold off on pull requests for now**, including documentation changes.
Birlinn is in early development, and the architecture and public interfaces
are changing quickly. We plan to start accepting pull requests closer to our
first release. We'll update this page when that changes.

If you have a feature in mind, tell us what you're building, which devices
you care about, and where the proposed design gets in your way. A concrete
example is enough to start a discussion.


## How maintainers propose changes to Rune

We use the [Rune fork](https://github.com/jtwebman/rune) for development.
Keep its `dev` branch aligned with [upstream `dev`](https://github.com/anomalyco/rune/tree/dev).
When an app needs a feature that belongs in Rune, check the current API
and [existing issues](https://github.com/anomalyco/rune/issues) first.

1. Create a separate branch from the current `anomalyco/rune` `dev` commit.
   Keep each branch focused on one feature.
2. Include a minimal runnable Rune example and a test that demonstrates
   the behavior. Use public sample data and keep app code out of the diff.
3. Push the branch to the fork. Open an upstream issue or add to the
   matching discussion. Explain the use case, what happens today, the
   proposed behavior and why it helps. Include the example, run command,
   platforms tested and a link to the diff against the base commit.
4. Give maintainers a chance to weigh in before opening a pull request.
   Once upstream ships the change, update the pinned revision and rerun
   the affected platform tests.

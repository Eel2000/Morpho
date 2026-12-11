# Morpho: internal documents

This branch holds the project's internal documents: the build log, the milestones, the decisions and their reasons, the reviews and the device checks, and the original design of the API. They are kept for reference by the maintainer and the assistant working with him, outside the public documentation.

**This branch is never merged.** It shares no history with the code (an orphan branch, like `gh-pages`), so it cannot be merged by mistake into `phase/*`, `staging` or `main`. The repository is public: everything here can be read by anyone. Confidential material (licence plans, commercial terms) will move to a private repository.

| Path | Contents |
|---|---|
| [milestones.md](milestones.md) | The milestones M0 to M6: their goals, their pull requests, where each stands |
| [decisions.md](decisions.md) | The decisions taken, dated, with their reasons and where they are recorded |
| [discussions/](discussions) | Summaries of working sessions: what was asked, what was done, what is open |
| [docs/progress.md](docs/progress.md) | The build log, pull request by pull request, with the device checks, as it stood on 2026-12-11 |
| [docs/dsl.md](docs/dsl.md) | The V1 API design as accepted on 2026-12-02, including section 18, business and packaging decisions |
| [docs/controls.md](docs/controls.md) | The control catalogue with its milestones and dated decisions, as of the end of M4 |
| [docs/code-review.md](docs/code-review.md) | The code review of M4 (#112) and its eleven recommendations |
| [docs/demo/ios-m3.md](docs/demo/ios-m3.md), [docs/demo/ios-m4.md](docs/demo/ios-m4.md) | The M3 and M4 checks on the iOS simulator, screen by screen |
| [docs/demo/images/](docs/demo/images) | Every screenshot taken so far, including those the public documentation no longer shows |

The files under `docs/` are copies of the versions in `staging` before the documentation rewrite (#117 to #122). Their links to public documents point to `staging` on GitHub.

## Conventions

- Add to this branch directly: there is no pull request for internal notes.
- A discussion summary goes in `discussions/<date>.md`. A decision goes in `decisions.md`, with its date, its reason and the pull request or document that carries it.
- Commits are authored by Eliezer BWANA, without AI attribution, like the rest of the repository.

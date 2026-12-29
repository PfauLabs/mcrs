---
name: orchestrate
description: Agent roles in mcrs, models, the shape of the work, when to stop, waiting, check budget, the hooks that enforce it, the brief template and the rules for parallel agents. Load when you start an agent and do not know which role or brief to use. Triggers - orchestrate, delegate, subagent, brief, fan out, parallel agents.
---

# Agents in mcrs

## Roles and models

The agent files in `.claude/agents/` set the model and the effort of each role.

| `subagent_type` | Model | Job |
|---|---|---|
| `implementer` | Sonnet | One code change from a specification or an issue, one commit |
| `reviewer` | Opus | One review of a branch; see the skill `review-pr` |
| `Explore` | Haiku | A search when the target is not known; returns paths with lines |
| `log-reader` | Haiku | The failures of a test run, a build or a CI job |
| `spec-author` | Opus | One specification under `docs/spec/`; the only role that reads the reference |
| `fork` | This session | A job that needs the whole context of this session |

- Do not pass `model` for `implementer`. The agent file sets Sonnet, and Sonnet is the
  default for every code step.
- Give `implementer` the model `opus` only for a step that needs a design choice inside
  the code: a new public type, a cross-crate seam, a concurrency rule. Write the reason
  in the `Model:` line of the brief. A large step, a hard bug or an important pull
  request is not a reason.
- The agent files come from the worktree of the session. An old branch keeps old agent
  files and old models. Rebase the branch on `main` before you start agents from it.
- Give `implementer` the model `haiku` for a mechanical step: a rename, a move, a
  generated edit, a fix that the brief states line by line.
- The orchestrator decides and briefs. Code changes go to `implementer`, and the checks
  of a step run in the agent that owns it. The orchestrator edits itself only to fold a
  review fix into its commit (skill `review-pr`) or to make a change smaller than a brief.

The hook `.claude/hooks/agent-guard.sh` runs `Explore` and `log-reader` on Haiku.

## The shape of the work

- One task of the code owner is one branch and one pull request. Merge the work of the
  agents into that branch.
- Do not open an issue for a step, a finding or a follow-up. Put it in the pull request
  body.
- Open a second pull request only when the owner asks for it, or when the first one
  is merged and the task goes on.
- The rules of `CONTRIBUTING.md` on the size and the split of a pull request are for
  outside contributors.

## Agent lifetime

One pull request is not one agent. The cost of an agent grows with its context and its
number of turns, and an agent that lives for hours costs most of the budget.

- An `implementer` does one step of the pull request and ends. A step fits in about 150
  turns and 150k tokens of context.
- When a step grows past that, the agent stops and reports its state. Start a new agent
  with a hand-off for the rest.
- When the goal of a step changes, end the agent and start a new one. Do not send a new
  goal through `SendMessage`.
- The review rounds, the bot review and the CI fixes go to the orchestrator or to a new
  short agent, not to the implementer that wrote the code.
- Restart the orchestrator session through the skill `handoff` when its context passes
  200k tokens, and at least once a day.
- A search with an unknown target goes to `Explore`. Put several searches in one command.

## When to stop

Stop and ask the owner only for one of these:

- an action that cannot be undone: a force push to a shared branch, a delete of a
  branch with unmerged work, a change on a server;
- a publication outside the repository: a release, a comment in another project, a
  message to a person;
- a choice that changes the goal of the task.

For any other question, decide. Ask Fable or run `/the-fool` when the choice is hard.
Record the decision and go on. Collect the questions for the owner at the start of the
task and ask them once, in the form of `/lplan`.

## Decisions

A design decision goes into an RFD under `docs/rfd/`, with its reason and the options
that the owner rejected. A new RFD or a change of an RFD goes in the pull request of the
code that needs it. A hand-off holds the state of the work, not the reasons; see the
skill `handoff`.

## Skeleton before logic

A plan in prose does not show the structural defects that the linters find. A review of
the text misses them too. Most redesigns after the code came from a cycle, a layer edge, a
leak or a file count that a skeleton shows before the logic exists.

- A new subsystem, a new crate or a move of code between crates starts with a skeleton
  commit. The skeleton holds:
  - the `Cargo.toml` edges and the file list of each `src/`;
  - the types and the public items, each with the crate that uses it;
  - the systems with their schedules and run conditions;
  - stub functions that already make the calls and the constructions between modules.
    korsai builds its module graph from calls and constructions, not from type names.
- For a new crate or a new subsystem, run `cargo run -p xtask -- lint` once on the skeleton
  commit. The plan is approved when it passes and the owner accepts the skeleton.
- The logic comes after the skeleton is approved. A step that must change the skeleton stops
  and reports; the orchestrator changes the skeleton.
- A change of a korsai or xtask rule reruns these checks on each open branch
  on the same day.

## Waiting

- Run a long command with `run_in_background: true`. The harness tells you when it
  exits.
- Run `cargo check`, `cargo clippy`, `cargo build` and `cargo nextest` with
  `run_in_background: true`. A developer machine can queue heavy cargo commands, and the
  wait counts toward the tool timeout.
- When a command prints that it waits for a slot, do not start the same command again.
- Wait for a line in a log or a file with `Monitor`.
- Do not poll with `sleep`, with `until` or with `while` loops in a `Bash` command. The hook
  `.claude/hooks/bash-guard.sh` denies them there. A `Monitor` command can use them.
- Give a progress line to the owner after each step that ends, not only at the end.

## Check budget

- An agent runs `cargo nextest run -p <crate>` for its crate once, at the end of its
  step, and `cargo run -p xtask -- commit` once, before its commit.
- While it works, an agent runs `cargo run -p xtask -- quick`. It checks comments and
  formatting. It compiles nothing.
- `cargo run -p xtask -- lint` runs once for a branch, before the push. The orchestrator runs
  it, in the background. No agent runs it after a step or after a review fix. The one
  exception is the skeleton commit of a new crate or subsystem. A failed run gets one fix
  and one rerun.
- Clippy is not a part of `lint`. An agent does not run clippy while it works.
- `cargo run -p xtask -- clippy` runs once, before the push. It runs after `lint`, not at the
  same time.
- To compile or check while you work, name the crate: `cargo check -p <crate>`. CI does the
  full check.
- `cargo check` and `cargo clippy` over the whole workspace are denied by
  `.claude/hooks/bash-guard.sh`. A command without `-p` is such a command, also after `cd` into the
  directory of a crate. Always give `-p <crate>`.
- The prefix `MCRS_WORKSPACE_CHECK=1` permits one such command. Use it once, at the end of a
  change that touches many crates, such as a rename or the removal of an attribute.
- `cargo clippy` does not deny warnings. It does not replace `xtask clippy`.
- `cargo run -p xtask -- test` runs once, before the push. CI runs the full suite.
- A run that fails gives one fix and one rerun of the failed tests only.

## Measurements

- The first number comes within 15 minutes: a short benchmark on one input.
- Compare before and after on the same machine and the same input.
- A run longer than 10 minutes needs a reason in the brief.

## Debt

- `.lint-expectations`, `.korsai-baseline.json`, `#[allow(..)]` and `korsai-ignore`
  belong to the owner. A finding is a design problem: change the design.
- The hook `.claude/hooks/edit-guard.sh` denies an edit that adds an `allow` or a
  `korsai-ignore`, or that edits a baseline file.
- `cargo run -p xtask -- lint-baseline` is allowed only when the debt goes down.

## The brief

An agent does not see this conversation or the skills that its parent loaded.

```text
Goal: <one change, one sentence>.
Model: default | opus, because <the design choice of this step>.
Worktree and branch: <path>, <branch>. Base commit: <sha>.
Files: <paths with the line ranges you already know>.
Read first: <at most two documents, with section names>.
Sources: <implementer: the specification only, never the reference; a gap is a question to me.>
Tests: none, unless this brief names the test to write.
Check: cargo nextest run -p <crate>, once at the end; cargo run -p xtask -- quick while you work. No xtask lint: the orchestrator runs it once, before the push.
Done when: <the result that someone can observe>.
Report: commit, files changed, the tail of the check output, open points.
```

A brief for a specification says: no class, method or field name of the
reference code, and no path or line number of it, in the text
(`docs/clean-room.md`).

## Parallel agents

- Agents that run in parallel do not edit the same files. Order the steps that
  share a file.
- One agent for each worktree and each target directory.
- Merge a rename across the workspace before you start work on top of it.

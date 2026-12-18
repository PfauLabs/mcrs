---
name: orchestrate
description: Agent roles in mcrs, what the hook agent-guard.sh enforces, the brief template and the rules for parallel agents. Load when you start an agent and do not know which role or brief to use. Triggers - orchestrate, delegate, subagent, brief, fan out, parallel agents.
---

# Agents in mcrs

## Roles

The agent files in `.claude/agents/` set the model and the effort of each role.

| `subagent_type` | Job |
|---|---|
| `implementer` | One code change from a specification or an issue, one commit |
| `reviewer` | One review of a branch; see the skill `review-pr` |
| `Explore` | A search when the target is not known; returns paths with lines |
| `log-reader` | The failures of a test run, a build or a CI job |
| `spec-author` | One specification under `docs/spec/`; the only role that reads the reference |
| `fork` | A job that needs the whole context of this session |

The hook `.claude/hooks/agent-guard.sh` denies a call without `subagent_type`,
and a `general-purpose` call without `model`. It runs `Explore` and
`log-reader` on Haiku.

## The brief

An agent does not see this conversation or the skills that its parent loaded.

```text
Goal: <one change, one sentence>.
Worktree and branch: <path>, <branch>. Base commit: <sha>.
Files: <paths with the line ranges you already know>.
Read first: <at most two documents, with section names>.
Sources: <implementer: the specification only, never the reference; a gap is a question to me.>
Check: cargo nextest run -p <crate>.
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

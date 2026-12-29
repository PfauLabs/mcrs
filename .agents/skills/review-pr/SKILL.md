---
name: review-pr
description: The review pass of a branch in mcrs - correctness, less code, tests, style and clean room in one new reviewer agent, then verify each finding and apply the valid ones. Load when the owner asks for a review of a branch, a diff or a pull request. Triggers - review, code review, review the PR, simplify, check for bloat, over-engineering.
---

# Review of a branch

One pass after the last commit of the change. Do not run a second review skill
or a second reviewer beside it.

## Who reviews

A new agent with `subagent_type: reviewer`, which did not write the code. Give it
the diff range, not your conclusions:

```text
Review `git diff origin/main...HEAD` in <worktree>. Read the issue <N> and the
specification rules <ids> that the change implements, and work out the expected
result before you read the diff.
```

## What the reviewer looks for

1. **Correctness.** A wrong result, a panic in library code, an allocation or a
   wait on a hot path, state that two owners write, a difference from the
   specification rule the code cites.
2. **Less code.** A type, a parameter, a trait or an option that no caller
   needs; code that the standard library, Bevy or the workspace already gives;
   a compatibility path beside the new one; a trait, a wrapper, a file or a
   crate whose only reason is a rule or a lint; a new crate without a reason
   of RFD 51.
3. **Tests.** A test that cannot fail because of our code or repeats another
   test. Flag each added fixture file of more than 200 lines.
4. **Style.** `rust-style` and `AGENTS.md`: comments, `Arc`, `dyn` or a lock,
   layering, two public paths for one item, a paragraph that restates the code.
5. **Structure.** The rules that the linters check, so that a finding comes
   from the review and not from CI:
   - a cycle between crates or between sibling modules, counting calls and
     constructions;
   - a crate edge against the layer order of `CLAUDE.md`, or Bevy below layer 5
     as a requirement;
   - a dependency used for one item; a public item without a user in the
     workspace or used only by tests; a public field that other crates write;
   - an impl away from its type; a re-export of an old path;
   - more than 15 entries in one `src/`; a file of more than 2000 lines;
   - logic in a Bevy crate that belongs in a crate without Bevy; a system
     without a run condition; an allocation or a wait in a tick system.
6. **Clean room.** A name of the reference code in code, comments, tests, notes
   or the commit message (`docs/clean-room.md`).

## What you do with the findings

- Check each finding against the code before you act on it. A reviewer is
  often wrong.
- Apply each valid finding. Fold the fix into the commit it belongs to
  (`git commit --fixup=<commit>`, then `git rebase --autosquash <base>`).
- Give each rejected finding one line with the reason, in your report.
- Run the scoped tests of the crates the fixes touch.
- Do not run `cargo run -p xtask -- lint` after the fixes. It runs once for a
  branch, before the push (skill `orchestrate`, "Check budget").

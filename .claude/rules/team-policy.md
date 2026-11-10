# Team Policy & Rule Precedence

- `SPEC.md` says **what** to build and why; `.claude/rules/*.md` say **how** to write it. Don't copy spec content
  into rules — reference the section (`SPEC.md §11.5`).
- Project rules take precedence over personal instructions. Personal files may only ADD stricter constraints.
- A spec decision changes only by editing `SPEC.md` first (with the date and reason), then the code.
- Before ending any task that changed code, run a compliance pass of the full uncommitted diff against every file
  in `.claude/rules/`, rule by rule, and report one line per outcome: violations fixed, violations left (with why),
  or "rules pass: clean".

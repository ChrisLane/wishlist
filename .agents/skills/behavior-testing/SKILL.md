---
name: behavior-testing
description: Use when implementing or changing application behavior, especially authentication, authorization, or security-sensitive flows. Ensures tests directly exercise the changed behavior.
---

# Behavior testing

For every behavior change:

1. Identify the observable behavior and its important allowed, rejected, and boundary cases before editing.
2. Add/update tests that exercise those cases directly. A broad suite passing is not evidence that a feature is covered unless its specific scenario runs.
3. For browser-facing changes, add Playwright coverage for the user journey and relevant failure/replay paths. For lower-level validation or database invariants, add Rust tests as well.
4. Use only the disposable test infrastructure described in `AGENTS.md`; never point tests at a normal development, staging, or production database.
5. Run the new test through the documented local test command, inspect its output, and state precisely what passed and what remains untested.
6. If the change adds or modifies a SQL migration, update the backup compatibility fixture and run `npm run test:backup:local`. Do not commit or push the migration unless this check passes.

For registration invites, coverage should include:

- signup is unavailable after bootstrap without an invite;
- an authenticated user can create a link and a valid link completes signup;
- used/replayed links are rejected at both page and registration-start boundaries;
- expired invite tokens are rejected.

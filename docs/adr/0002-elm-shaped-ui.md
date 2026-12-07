# 0002: UI is a pure update function plus effect commands

Status: accepted

## Context

The GUI has long-running effects (scan, copy, dialogs) and must stay
testable without a display.

## Decision

`model::update(Model, Msg) -> (Model, Vec<Cmd>)` is pure. Views are
functions from `&Model` to `Vec<Msg>`. Only `shell.rs` performs effects:
it runs commands on worker threads and feeds results back as messages.
Screens are enum variants, so a finished scan cannot coexist with a running
one.

## Consequences

Flow scenarios run as plain Gherkin against `update`. View tests run
headless through `egui_kittest`. Cancellation is a shared atomic flag, the
only shared state.

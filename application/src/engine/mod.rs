//! The engine: receives commands and queries, runs plans and publishes events.

#[expect(
    dead_code,
    reason = "the engine starts using the conversions in the next commit"
)]
mod conversion;

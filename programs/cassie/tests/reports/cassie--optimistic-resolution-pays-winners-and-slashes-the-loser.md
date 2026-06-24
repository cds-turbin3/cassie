## Cassie: optimistic resolution pays winners and slashes the loser — PASS

> Two answerers stake YES and one stakes NO on the same question. YES carries 2/3 of the reputation-weighted vote, and the NO minority (33.3%) sits below the 35% divergence threshold, so `close_proposers` resolves the question optimistically (no council). At settle the NO stake is slashed 50%; the bounty plus that slash, net of the treasury fee, is split evenly across the two correct YES answerers. Claims then drain the pool to exactly zero.

Source: [`tests/test_spec_optimistic.rs`](../test_spec_optimistic.rs), fn `optimistic_resolution_pays_winners_and_slashes_losers`. Index: [reports/index.md](./index.md).

### Admin initializes the oracle config

### Questioner asks, depositing a 500_000 bounty into the pool

- [x] pool holds the bounty: `Some(500000)`

### Two answerers stake YES, one stakes NO (MIN_STAKE each)

- [x] yes_count: `2`
- [x] no_count: `1`
- [x] total_yes_weight: `10000000`
- [x] total_no_weight: `5000000`
- [x] pool = bounty + 3 stakes: `Some(15500000)`

### Answer window closes; cranker aggregates the vote

- [x] resolved YES: `true`
- [x] resolver is Optimistic: `Optimistic`

### Dispute window closes; cranker settles

- [x] treasury received its cut: `Some(1500)`
- [x] per_answer_reward: `1499250`

### Winners claim stake + reward; the loser claims slashed stake

- [x] winner walks with stake + reward: `Some(6499250)`
- [x] winner walks with stake + reward: `Some(6499250)`
- [x] loser recovers half its stake: `Some(2500000)`

### Conservation: the pool drained to exactly zero

- [x] pool empty after all claims: `Some(0)`

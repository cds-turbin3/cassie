## Cassie defect: a stranger claims a council voter's payout — PASS

> The `council_vote` slot in claim_reward is unbound the same way the `dispute` slot is. Mallory passes a council member's CouncilVote account and collects that member's 275_000 payout. `CouncilVote.member` is never checked against the claimer.

Source: [`tests/test_defect_claim_theft.rs`](../test_defect_claim_theft.rs), fn `mallory_steals_a_council_voters_payout_today`. Index: [reports/index.md](./index.md).

### Before: Mallory's wallet is empty; Council1 is owed per_vote

- [x] Mallory wallet empty: `Some(0)`
- [x] the vote belongs to Council1: `Az5PPiFoQEfqwtc7z137xUXcXh3aZYEwL1HPL9aJP3bP`

### Attack: Mallory claims, passing Council1's vote account

### After: Council1's payout landed in Mallory's wallet

- [x] Mallory took the council payout: `Some(275000)`
- [x] Council1's vote was closed by the thief: `false`

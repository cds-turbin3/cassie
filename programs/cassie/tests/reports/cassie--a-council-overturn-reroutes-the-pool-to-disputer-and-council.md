## Cassie: a council overturn reroutes the pool to disputer and council — PASS

> Two answerers stake YES; with no opposition the question resolves YES optimistically. A disputer bonds the NO side, escalating to council. Two council members vote NO and finalize, overturning the result. At settle the (now-wrong) YES answerers are slashed 50%, the disputer collects bond + a 25% cut of the answer slash, and the council voters split a 10% council pool. Note the winning side had zero answerers, so the answer-reward pool is orphaned (per_answer_reward = 0): it stays in the pool until close_question sweeps it.

Source: [`tests/test_spec_escalation.rs`](../test_spec_escalation.rs), fn `council_overturn_rewards_disputer_and_slashes_proposers`. Index: [reports/index.md](./index.md).

### Init, ask, two YES answers

### Close: resolves YES optimistically (no opposition)

- [x] optimistic result is YES: `true`

### Disputer bonds the NO side -> escalates to council

- [x] question escalated: `true`
- [x] pool now holds bounty + 2 stakes + dispute bond: `Some(15500000)`

### Two council members vote NO (bond 0), then finalize

- [x] council overturned to NO: `false`
- [x] resolver is Council: `Council`

### Settle the council-resolved question

- [x] treasury cut: `Some(2750)`
- [x] council_reward_per_vote: `275000`
- [x] per_answer_reward orphaned (no correct answerers): `0`
- [x] disputer resolved as winner: `true`
- [x] disputer reward = bond + 25% slash: `6250000`

### Everyone claims their own position

- [x] disputer paid: `Some(6250000)`
- [x] council voter paid per_vote: `Some(275000)`
- [x] council voter paid per_vote: `Some(275000)`
- [x] slashed answerer recovers half: `Some(2500000)`
- [x] slashed answerer recovers half: `Some(2500000)`

### The orphaned winners' pool remains, awaiting close_question

- [x] orphaned answer pool stranded in the vault: `Some(3697250)`

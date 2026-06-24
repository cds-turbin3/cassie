## Cassie defect: a stranger claims the disputer's reward — PASS

> After a council overturn, settle credits the disputer 6_250_000 (their 5_000_000 bond back plus a 25% cut of the slash). Mallory, who only ever proposed an answer (so they hold a Reputation account), calls claim_reward passing the disputer's DisputeConfig in the unbound `dispute` slot. The program never checks `dispute.disputer == claimer`, so it pays the disputer's reward into Mallory's wallet and closes the record. The disputer is then locked out.

Source: [`tests/test_defect_claim_theft.rs`](../test_defect_claim_theft.rs), fn `mallory_steals_the_disputers_reward_today`. Index: [reports/index.md](./index.md).

### Before: Mallory spent their whole stake bonding an answer

- [x] Mallory wallet empty: `Some(0)`
- [x] the reward is owed to the disputer: `ArXqZAeqT27617g7Ev58UjyAr6q4BdER1np6ECsGXtxM`
- [x] reward sitting unclaimed: `6250000`

### Attack: Mallory claims, passing the disputer's dispute account

### After: the disputer's reward landed in Mallory's wallet

- [x] Mallory walked off with the reward: `Some(6250000)`
- [x] the dispute record was closed by the thief: `false`

### And the rightful disputer is now locked out

- [x] disputer got nothing: `Some(0)`

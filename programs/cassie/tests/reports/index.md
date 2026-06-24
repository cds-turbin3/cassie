# Cassie behavioral spec: reports

These are the Markdown reports the spec suite renders, one per scenario. Each runs the real compiled program in litesvm, asserts every amount, and (because the actors are deterministic) renders byte-for-byte the same way each run, so a diff here is a behavior change worth reading.

How they regenerate: `cargo test` writes them under `target/md-reports/`; this directory is a committed snapshot of that output. Each report carries a `Source:` line linking back to the test that produced it, and each test carries a `// Report:` comment linking forward to its output, so you can hop either direction.

## Resolution paths

| Report | What it pins | Source |
|---|---|---|
| [Optimistic resolution](./cassie--optimistic-resolution-pays-winners-and-slashes-the-loser.md) | ask → propose → close → settle → claim. Two YES outweigh one NO (minority 33.3% below the 35% divergence threshold), the loser is slashed 50%, and the pool drains to exactly zero. | [`test_spec_optimistic.rs`](../test_spec_optimistic.rs) :: `optimistic_resolution_pays_winners_and_slashes_losers` |
| [Council overturn](./cassie--a-council-overturn-reroutes-the-pool-to-disputer-and-council.md) | A NO dispute escalates a YES-resolved question to council, which overturns it. The disputer and council voters are paid; the winners' reward pool is orphaned (no correct answerers) and stranded until `close_question`. | [`test_spec_escalation.rs`](../test_spec_escalation.rs) :: `council_overturn_rewards_disputer_and_slashes_proposers` |

## Findings

The claim-authorization defect: `claim_reward` ties the `answer` account to the signer through its PDA seeds, but leaves `dispute` and `council_vote` as bare `#[account(mut)]`. Neither handler checks `DisputeConfig.disputer` or `CouncilVote.member` against the caller, so any prior participant claims another party's payout. (Devnet, no funds at risk. The fix is one binding per account: compare `dispute.disputer` and `council_vote.member` against the claimer, the way the `answer` slot already does through its seeds.)

| Report | What it pins | Source |
|---|---|---|
| [A stranger claims the disputer's reward](./cassie-defect--a-stranger-claims-the-disputer-s-reward.md) | Mallory passes the disputer's `DisputeConfig` and collects the 6_250_000 reward; the rightful disputer is then locked out. | [`test_defect_claim_theft.rs`](../test_defect_claim_theft.rs) :: `mallory_steals_the_disputers_reward_today` |
| [A stranger claims a council voter's payout](./cassie-defect--a-stranger-claims-a-council-voter-s-payout.md) | The same unbound-slot shape on `council_vote`: Mallory collects a council member's 275_000 payout. | [`test_defect_claim_theft.rs`](../test_defect_claim_theft.rs) :: `mallory_steals_a_council_voters_payout_today` |

The same file holds two checks that do not render a report: `the_answer_path_is_seed_protected` (the control proving the answer slot rejects a foreign account, the asymmetry that marks the other two as oversights) and two `#[ignore]`d `*_after_fix` guards that assert the intended binding and flip green once it lands.

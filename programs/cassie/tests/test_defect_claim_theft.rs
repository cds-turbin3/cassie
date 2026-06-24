//! Defect: `claim_reward` does not bind the `dispute` or `council_vote`
//! accounts to the signer, so anyone can claim another participant's payout.
//!
//! In `claim_reward` (reward.rs) the three claimable positions are not treated
//! alike:
//!
//!   answer        seeds = [ANSWER_SEED, hash, claimer.key()]   <- bound
//!   dispute       #[account(mut)]                              <- unbound
//!   council_vote  #[account(mut)]                              <- unbound
//!
//! `DisputeConfig` carries a `disputer: Pubkey` and `CouncilVote` carries a
//! `member: Pubkey`, but `settle_dispute` / `settle_council` never compare
//! either against `claimer`. They read the reward, pay it into the caller's
//! ATA, mark the record claimed, and close it to the caller. Since the dispute
//! and council-vote PDAs derive from the public question `hash`, any caller who
//! holds a Reputation account (the one prerequisite on the caller) can drain
//! another party's reward and lock the rightful owner out.
//!
//! These tests pin BOTH sides of the finding, per the brief:
//!   * the `*_today` tests pass, documenting the theft as the program behaves now;
//!   * the `#[ignore]`d `*_after_fix` tests state the intended guard. They send
//!     the same theft and assert it is REJECTED, so they stay red until a
//!     `has_one` / signer binding is added, then flip green.

mod common;
use common::*;

use anchor_litesvm::{Report, Signer, TestHelpers};

const BOUNTY: u64 = 500_000;

const DISPUTE_REWARD: u64 = 6_250_000; // bond 5_000_000 + 25% of the 5_000_000 answer slash
const COUNCIL_PER_VOTE: u64 = 275_000; // 10% council pool (550_000) split across 2 voters

// ---- theft as the program behaves today (passing) -------------------------

// Report: reports/cassie-defect--a-stranger-claims-the-disputer-s-reward.md
#[test]
fn mallory_steals_the_disputers_reward_today() {
    let mut md = Report::new(
        "Cassie defect: a stranger claims the disputer's reward",
        "After a council overturn, settle credits the disputer 6_250_000 (their \
         5_000_000 bond back plus a 25% cut of the slash). Mallory, who only ever \
         proposed an answer (so they hold a Reputation account), calls \
         claim_reward passing the disputer's DisputeConfig in the unbound \
         `dispute` slot. The program never checks `dispute.disputer == claimer`, \
         so it pays the disputer's reward into Mallory's wallet and closes the \
         record. The disputer is then locked out.",
    );

    md.note(
        "Source: [`tests/test_defect_claim_theft.rs`](../test_defect_claim_theft.rs), \
         fn `mallory_steals_the_disputers_reward_today`. \
         Index: [reports/index.md](./index.md).",
    );

    let mut ctx = new_ctx();
    let s = drive_to_council_settled(&mut ctx, [3u8; 32], BOUNTY);
    let dispute = dispute_pda(&ctx, &s.hash);

    md.step("Before: Mallory spent their whole stake bonding an answer");
    md.check("Mallory wallet empty", Some(0), ctx.svm.token_balance(&ata(&s.mallory.pubkey())));
    let d: cassie::DisputeConfig = ctx.load(&dispute);
    md.check("the reward is owed to the disputer", s.disputer.pubkey(), d.disputer);
    md.check("reward sitting unclaimed", DISPUTE_REWARD, d.reward);

    md.step("Attack: Mallory claims, passing the disputer's dispute account");
    let ix = claim_ix(&ctx, &s.mallory.pubkey(), s.hash, None, Some(dispute), None);
    ctx.tx(&[&s.mallory]).ix(ix).send_ok();

    md.step("After: the disputer's reward landed in Mallory's wallet");
    md.check("Mallory walked off with the reward", Some(DISPUTE_REWARD), ctx.svm.token_balance(&ata(&s.mallory.pubkey())));
    md.check("the dispute record was closed by the thief", false, ctx.account_exists(&dispute));

    md.step("And the rightful disputer is now locked out");
    let ix = claim_ix(&ctx, &s.disputer.pubkey(), s.hash, None, Some(dispute), None);
    ctx.tx(&[&s.disputer]).ix(ix).send_err();
    md.check("disputer got nothing", Some(0), ctx.svm.token_balance(&ata(&s.disputer.pubkey())));
}

// Report: reports/cassie-defect--a-stranger-claims-a-council-voter-s-payout.md
#[test]
fn mallory_steals_a_council_voters_payout_today() {
    let mut md = Report::new(
        "Cassie defect: a stranger claims a council voter's payout",
        "The `council_vote` slot in claim_reward is unbound the same way the \
         `dispute` slot is. Mallory passes a council member's CouncilVote account \
         and collects that member's 275_000 payout. `CouncilVote.member` is never \
         checked against the claimer.",
    );

    md.note(
        "Source: [`tests/test_defect_claim_theft.rs`](../test_defect_claim_theft.rs), \
         fn `mallory_steals_a_council_voters_payout_today`. \
         Index: [reports/index.md](./index.md).",
    );

    let mut ctx = new_ctx();
    let s = drive_to_council_settled(&mut ctx, [4u8; 32], BOUNTY);
    let c1_vote = council_vote_pda(&ctx, &s.hash, &s.c1.pubkey());

    md.step("Before: Mallory's wallet is empty; Council1 is owed per_vote");
    md.check("Mallory wallet empty", Some(0), ctx.svm.token_balance(&ata(&s.mallory.pubkey())));
    let cv: cassie::CouncilVote = ctx.load(&c1_vote);
    md.check("the vote belongs to Council1", s.c1.pubkey(), cv.member);

    md.step("Attack: Mallory claims, passing Council1's vote account");
    let ix = claim_ix(&ctx, &s.mallory.pubkey(), s.hash, None, None, Some(c1_vote));
    ctx.tx(&[&s.mallory]).ix(ix).send_ok();

    md.step("After: Council1's payout landed in Mallory's wallet");
    md.check("Mallory took the council payout", Some(COUNCIL_PER_VOTE), ctx.svm.token_balance(&ata(&s.mallory.pubkey())));
    md.check("Council1's vote was closed by the thief", false, ctx.account_exists(&c1_vote));
}

// ---- the control: the answer path IS protected ----------------------------

#[test]
fn the_answer_path_is_seed_protected() {
    // The same claim that's wide open for disputes and council votes is closed
    // for answers: `answer`'s seeds include `claimer.key()`, so Mallory passing
    // the honest answerer's Answer account is rejected by Anchor before any
    // handler logic runs. This is the asymmetry that marks the dispute and
    // council slots as oversights, not intent.
    let mut ctx = new_ctx();
    let s = drive_to_council_settled(&mut ctx, [5u8; 32], BOUNTY);
    let honest_answer = answer_pda(&ctx, &s.hash, &s.honest.pubkey());

    let before = ctx.svm.token_balance(&ata(&s.mallory.pubkey()));
    let ix = claim_ix(&ctx, &s.mallory.pubkey(), s.hash, Some(honest_answer), None, None);
    ctx.tx(&[&s.mallory]).ix(ix).send_err();
    assert_eq!(before, ctx.svm.token_balance(&ata(&s.mallory.pubkey())));
}

// ---- intended behavior: red until the binding is added --------------------

#[test]
#[ignore = "states the intended guard; red until claim_reward binds dispute.disputer to the signer"]
fn claim_rejects_a_foreign_dispute_after_fix() {
    let mut ctx = new_ctx();
    let s = drive_to_council_settled(&mut ctx, [6u8; 32], BOUNTY);
    let dispute = dispute_pda(&ctx, &s.hash);

    // Intended: a caller who is not the disputer must be rejected. Today the
    // program accepts this, so send_err panics here and the test shows red.
    let ix = claim_ix(&ctx, &s.mallory.pubkey(), s.hash, None, Some(dispute), None);
    ctx.tx(&[&s.mallory]).ix(ix).send_err();
}

#[test]
#[ignore = "states the intended guard; red until claim_reward binds council_vote.member to the signer"]
fn claim_rejects_a_foreign_council_vote_after_fix() {
    let mut ctx = new_ctx();
    let s = drive_to_council_settled(&mut ctx, [7u8; 32], BOUNTY);
    let c1_vote = council_vote_pda(&ctx, &s.hash, &s.c1.pubkey());

    let ix = claim_ix(&ctx, &s.mallory.pubkey(), s.hash, None, None, Some(c1_vote));
    ctx.tx(&[&s.mallory]).ix(ix).send_err();
}

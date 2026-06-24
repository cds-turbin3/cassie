//! Behavioral spec: the optimistic (undisputed) resolution path.
//!
//! ask -> propose (two YES, one NO) -> close_proposers -> settle -> claim.
//! Two YES answers outweigh one NO (minority 33.3% < the 35% divergence
//! threshold), so the question resolves optimistically without council. The
//! losing NO answerer is slashed 50%; that slash plus the bounty funds the
//! winners' reward. Every number below is pinned: the report under
//! `target/md-reports/` is a byte-stable baseline.

mod common;
use common::*;

use anchor_litesvm::{Pubkey, Report, Signer, TestHelpers};

const BOUNTY: u64 = 500_000;

// Report: reports/cassie--optimistic-resolution-pays-winners-and-slashes-the-loser.md
#[test]
fn optimistic_resolution_pays_winners_and_slashes_losers() {
    let mut md = Report::new(
        "Cassie: optimistic resolution pays winners and slashes the loser",
        "Two answerers stake YES and one stakes NO on the same question. YES \
         carries 2/3 of the reputation-weighted vote, and the NO minority \
         (33.3%) sits below the 35% divergence threshold, so `close_proposers` \
         resolves the question optimistically (no council). At settle the NO \
         stake is slashed 50%; the bounty plus that slash, net of the treasury \
         fee, is split evenly across the two correct YES answerers. Claims then \
         drain the pool to exactly zero.",
    );

    md.note(
        "Source: [`tests/test_spec_optimistic.rs`](../test_spec_optimistic.rs), \
         fn `optimistic_resolution_pays_winners_and_slashes_losers`. \
         Index: [reports/index.md](./index.md).",
    );

    let mut ctx = new_ctx();

    // Cast: an admin, a treasury sink, a questioner, three answerers. Council
    // members exist only to satisfy config init on this path.
    let admin = funded_actor(&mut ctx, "admin", 0);
    let (treasury, treasury_ata) = treasury_account(&mut ctx, "Treasury");
    let questioner = funded_actor(&mut ctx, "Questioner", BOUNTY);
    let yes1 = funded_actor(&mut ctx, "Yes1", MIN_STAKE);
    let yes2 = funded_actor(&mut ctx, "Yes2", MIN_STAKE);
    let no1 = funded_actor(&mut ctx, "No1", MIN_STAKE);
    let c1 = ctx.cast_actor("Council1").pubkey();
    let c2 = ctx.cast_actor("Council2").pubkey();
    let c3 = ctx.cast_actor("Council3").pubkey();
    let mut council = [Pubkey::default(); 9];
    council[..3].copy_from_slice(&[c1, c2, c3]);

    let hash = [1u8; 32];

    md.step("Admin initializes the oracle config");
    let ix = init_config_ix(&ctx, &admin.pubkey(), treasury, council, 3);
    ctx.tx(&[&admin]).ix(ix).send_ok();

    md.step("Questioner asks, depositing a 500_000 bounty into the pool");
    let ix = ask_ix(&ctx, &questioner.pubkey(), hash, BOUNTY);
    ctx.tx(&[&questioner]).ix(ix).send_ok();
    let pool = pool_ata(&ctx, &hash);
    md.check("pool holds the bounty", Some(BOUNTY), ctx.svm.token_balance(&pool));

    md.step("Two answerers stake YES, one stakes NO (MIN_STAKE each)");
    for (kp, side) in [(&yes1, true), (&yes2, true), (&no1, false)] {
        let ix = propose_ix(&ctx, &kp.pubkey(), hash, MIN_STAKE, side);
        ctx.tx(&[kp]).ix(ix).send_ok();
    }
    let q: cassie::Question = ctx.load(&question_pda(&ctx, &hash));
    md.check("yes_count", 2u32, q.yes_count);
    md.check("no_count", 1u32, q.no_count);
    // Fresh reputations: weight == stake, so YES leads 10M to 5M.
    md.check("total_yes_weight", (MIN_STAKE as u128) * 2, q.total_yes_weight);
    md.check("total_no_weight", MIN_STAKE as u128, q.total_no_weight);
    md.check(
        "pool = bounty + 3 stakes",
        Some(BOUNTY + 3 * MIN_STAKE),
        ctx.svm.token_balance(&pool),
    );

    md.step("Answer window closes; cranker aggregates the vote");
    ctx.svm.advance_seconds(ANSWER_WINDOW + 1);
    let ix = close_proposers_ix(&ctx, &admin.pubkey(), hash);
    ctx.tx(&[&admin]).ix(ix).send_ok();
    let outcome: cassie::Outcome = ctx.load(&outcome_pda(&ctx, &hash));
    md.check("resolved YES", true, outcome.result);
    md.check("resolver is Optimistic", cassie::Resolver::Optimistic, outcome.resolver);

    md.step("Dispute window closes; cranker settles");
    ctx.svm.advance_seconds(DISPUTE_WINDOW + 1);
    let ix = settle_ix(&ctx, &admin.pubkey(), hash, treasury_ata, None, None);
    ctx.tx(&[&admin]).ix(ix).send_ok();

    // slash = 50% of the 5M NO stake = 2_500_000; gross = bounty + slash = 3_000_000;
    // treasury = 0.05% of gross = 1_500; distributable = 2_998_500; / 2 winners = 1_499_250.
    let q: cassie::Question = ctx.load(&question_pda(&ctx, &hash));
    md.check("treasury received its cut", Some(1_500), ctx.svm.token_balance(&treasury_ata));
    md.check("per_answer_reward", 1_499_250, q.per_answer_reward);

    md.step("Winners claim stake + reward; the loser claims slashed stake");
    let yes_payout = MIN_STAKE + 1_499_250; // 6_499_250
    for kp in [&yes1, &yes2] {
        let answer = answer_pda(&ctx, &hash, &kp.pubkey());
        let ix = claim_ix(&ctx, &kp.pubkey(), hash, Some(answer), None, None);
        ctx.tx(&[kp]).ix(ix).send_ok();
        md.check("winner walks with stake + reward", Some(yes_payout), ctx.svm.token_balance(&ata(&kp.pubkey())));
    }
    let answer = answer_pda(&ctx, &hash, &no1.pubkey());
    let ix = claim_ix(&ctx, &no1.pubkey(), hash, Some(answer), None, None);
    ctx.tx(&[&no1]).ix(ix).send_ok();
    md.check("loser recovers half its stake", Some(MIN_STAKE / 2), ctx.svm.token_balance(&ata(&no1.pubkey())));

    md.step("Conservation: the pool drained to exactly zero");
    md.check("pool empty after all claims", Some(0), ctx.svm.token_balance(&pool));
}

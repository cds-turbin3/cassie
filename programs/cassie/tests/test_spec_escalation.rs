//! Behavioral spec: the escalation path (dispute -> council -> finalize).
//!
//! ask -> propose (two YES) -> close_proposers (resolves YES optimistically)
//! -> dispute (claims NO) -> council_vote x2 (NO) -> finalize_council
//! (overturns to NO) -> settle -> claim. The council overturns the optimistic
//! result, so the two YES answerers are slashed, the disputer is rewarded, and
//! the council voters split the council pool. Everyone claims their OWN
//! position here; the theft variants live in `test_defect_claim_theft.rs`.

mod common;
use common::*;

use anchor_litesvm::{Pubkey, Report, Signer, TestHelpers};

const BOUNTY: u64 = 500_000;

// Report: reports/cassie--a-council-overturn-reroutes-the-pool-to-disputer-and-council.md
#[test]
fn council_overturn_rewards_disputer_and_slashes_proposers() {
    let mut md = Report::new(
        "Cassie: a council overturn reroutes the pool to disputer and council",
        "Two answerers stake YES; with no opposition the question resolves YES \
         optimistically. A disputer bonds the NO side, escalating to council. \
         Two council members vote NO and finalize, overturning the result. At \
         settle the (now-wrong) YES answerers are slashed 50%, the disputer \
         collects bond + a 25% cut of the answer slash, and the council voters \
         split a 10% council pool. Note the winning side had zero answerers, so \
         the answer-reward pool is orphaned (per_answer_reward = 0): it stays in \
         the pool until close_question sweeps it.",
    );

    md.note(
        "Source: [`tests/test_spec_escalation.rs`](../test_spec_escalation.rs), \
         fn `council_overturn_rewards_disputer_and_slashes_proposers`. \
         Index: [reports/index.md](./index.md).",
    );

    let mut ctx = new_ctx();

    let admin = funded_actor(&mut ctx, "admin", 0);
    let (treasury, treasury_ata) = treasury_account(&mut ctx, "Treasury");
    let questioner = funded_actor(&mut ctx, "Questioner", BOUNTY);
    let yes_a = funded_actor(&mut ctx, "YesA", MIN_STAKE);
    let yes_b = funded_actor(&mut ctx, "YesB", MIN_STAKE);
    let disputer = funded_actor(&mut ctx, "Disputer", MIN_DISPUTE_BOND);
    let c1 = funded_actor(&mut ctx, "Council1", 0);
    let c2 = funded_actor(&mut ctx, "Council2", 0);
    let c3 = ctx.cast_actor("Council3").pubkey();
    let mut council = [Pubkey::default(); 9];
    council[..3].copy_from_slice(&[c1.pubkey(), c2.pubkey(), c3]);

    let hash = [2u8; 32];
    let pool = pool_ata(&ctx, &hash);

    md.step("Init, ask, two YES answers");
    let ix = init_config_ix(&ctx, &admin.pubkey(), treasury, council, 3);
    ctx.tx(&[&admin]).ix(ix).send_ok();
    let ix = ask_ix(&ctx, &questioner.pubkey(), hash, BOUNTY);
    ctx.tx(&[&questioner]).ix(ix).send_ok();
    for kp in [&yes_a, &yes_b] {
        let ix = propose_ix(&ctx, &kp.pubkey(), hash, MIN_STAKE, true);
        ctx.tx(&[kp]).ix(ix).send_ok();
    }

    md.step("Close: resolves YES optimistically (no opposition)");
    ctx.svm.advance_seconds(ANSWER_WINDOW + 1);
    let ix = close_proposers_ix(&ctx, &admin.pubkey(), hash);
    ctx.tx(&[&admin]).ix(ix).send_ok();
    let outcome: cassie::Outcome = ctx.load(&outcome_pda(&ctx, &hash));
    md.check("optimistic result is YES", true, outcome.result);

    md.step("Disputer bonds the NO side -> escalates to council");
    let ix = dispute_ix(&ctx, &disputer.pubkey(), hash, MIN_DISPUTE_BOND, false);
    ctx.tx(&[&disputer]).ix(ix).send_ok();
    let q: cassie::Question = ctx.load(&question_pda(&ctx, &hash));
    md.check("question escalated", true, q.escalated);
    md.check("pool now holds bounty + 2 stakes + dispute bond", Some(BOUNTY + 2 * MIN_STAKE + MIN_DISPUTE_BOND), ctx.svm.token_balance(&pool));

    md.step("Two council members vote NO (bond 0), then finalize");
    for kp in [&c1, &c2] {
        let ix = council_vote_ix(&ctx, &kp.pubkey(), hash, false, 0);
        ctx.tx(&[kp]).ix(ix).send_ok();
    }
    ctx.svm.advance_seconds(COUNCIL_WINDOW + 1);
    let ix = finalize_ix(&ctx, &admin.pubkey(), hash);
    ctx.tx(&[&admin]).ix(ix).send_ok();
    let outcome: cassie::Outcome = ctx.load(&outcome_pda(&ctx, &hash));
    md.check("council overturned to NO", false, outcome.result);
    md.check("resolver is Council", cassie::Resolver::Council, outcome.resolver);

    md.step("Settle the council-resolved question");
    let dispute = dispute_pda(&ctx, &hash);
    let council_total = council_total_pda(&ctx, &hash);
    let ix = settle_ix(&ctx, &admin.pubkey(), hash, treasury_ata, Some(dispute), Some(council_total));
    ctx.tx(&[&admin]).ix(ix).send_ok();

    // gross = bounty(500_000) + answer_slash(50% of 10_000_000 = 5_000_000) = 5_500_000
    // treasury = 0.05% = 2_750; council_pool = 10% = 550_000; per_vote = 275_000.
    // dispute_share = 25% of answer_slash = 1_250_000; dispute.reward = bond + share = 6_250_000.
    let q: cassie::Question = ctx.load(&question_pda(&ctx, &hash));
    let d: cassie::DisputeConfig = ctx.load(&dispute);
    md.check("treasury cut", Some(2_750), ctx.svm.token_balance(&treasury_ata));
    md.check("council_reward_per_vote", 275_000, q.council_reward_per_vote);
    md.check("per_answer_reward orphaned (no correct answerers)", 0, q.per_answer_reward);
    md.check("disputer resolved as winner", true, d.resolved);
    md.check("disputer reward = bond + 25% slash", 6_250_000, d.reward);

    md.step("Everyone claims their own position");
    // Disputer collects bond + reward.
    let ix = claim_ix(&ctx, &disputer.pubkey(), hash, None, Some(dispute), None);
    ctx.tx(&[&disputer]).ix(ix).send_ok();
    md.check("disputer paid", Some(6_250_000), ctx.svm.token_balance(&ata(&disputer.pubkey())));

    // Council voters each take per_vote (their bond was 0).
    for kp in [&c1, &c2] {
        let cv = council_vote_pda(&ctx, &hash, &kp.pubkey());
        let ix = claim_ix(&ctx, &kp.pubkey(), hash, None, None, Some(cv));
        ctx.tx(&[kp]).ix(ix).send_ok();
        md.check("council voter paid per_vote", Some(275_000), ctx.svm.token_balance(&ata(&kp.pubkey())));
    }

    // The two YES answerers are now wrong: each recovers half its stake.
    for kp in [&yes_a, &yes_b] {
        let answer = answer_pda(&ctx, &hash, &kp.pubkey());
        let ix = claim_ix(&ctx, &kp.pubkey(), hash, Some(answer), None, None);
        ctx.tx(&[kp]).ix(ix).send_ok();
        md.check("slashed answerer recovers half", Some(MIN_STAKE / 2), ctx.svm.token_balance(&ata(&kp.pubkey())));
    }

    md.step("The orphaned winners' pool remains, awaiting close_question");
    // pool started 15_500_000; minus treasury 2_750; minus disputer 6_250_000;
    // minus council 550_000; minus 2 x 2_500_000 slashed-stake refunds = 3_697_250.
    md.check("orphaned answer pool stranded in the vault", Some(3_697_250), ctx.svm.token_balance(&pool));
}

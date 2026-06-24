//! Shared harness for the Cassie behavioral spec.
//!
//! Cassie was written without the anchor-litesvm `Bundle` derives, so every
//! instruction is built by hand from the program's generated `accounts` and
//! `instruction` modules and sent through `Tx::ix`. The verbs below are pure
//! instruction builders (they borrow `&AnchorContext` to derive PDAs); the
//! caller owns the send, so the same verb serves both the happy path
//! (`.send_ok()`) and the failure path (`.send_err_named(..)`).
//!
//! These by-hand builders could collapse into `ctx.tx(..).build(bundle, args)`
//! if the program adopted the framework: add `#[derive(Accounts,
//! BundledPubkeys)]` to each `#[derive(Accounts)]` struct (host-gated with
//! `#[cfg_attr(not(target_os = "solana"), ..)]` so the SBF binary stays clean)
//! and a `#[derive(Bundle)]` pubkey struct per instruction. Then `.build`
//! assembles the account metas (injecting `Program<'info, T>` slots and
//! resolving `Lazy` fields), and a verb is one line. We build by hand here to
//! spec the program exactly as published, without touching how it is written.
//!
//! The mint is the one piece of fabrication Cassie forces on us: every token
//! instruction pins `address = USDC_PUBKEY`, a fixed constant with no keypair,
//! so we set that mint account directly and fund each party's ATA the same way.

#![allow(dead_code)]

use anchor_litesvm::{
    AnchorContext, Instruction, Pubkey, Signer, TestHelpers, TokenFabrication, TokenProgram,
};
use anchor_lang::{InstructionData, ToAccountMetas};
use spl_associated_token_account::get_associated_token_address;

pub const CASSIE_SO: &str = "../../target/deploy/cassie.so";

pub const USDC_DECIMALS: u8 = 6;
pub const MIN_STAKE: u64 = 5_000_000;
pub const MIN_DISPUTE_BOND: u64 = 5_000_000;

// Config windows, all in seconds; the floors `initialize_config` enforces.
pub const ANSWER_WINDOW: i64 = 3_600;
pub const DISPUTE_WINDOW: i64 = 7_200;
pub const COUNCIL_WINDOW: i64 = 86_400;
pub const DIVERGENCE_BPS: u64 = 3_500;
pub const SLASH_BPS: u64 = 5_000;
pub const TREASURY_BPS: u64 = 5;
pub const COUNCIL_BPS: u64 = 1_000;

pub fn token_program_id() -> Pubkey {
    TokenProgram::Spl.id()
}

// ---- PDA derivation -------------------------------------------------------

pub fn config_pda(ctx: &AnchorContext) -> Pubkey {
    ctx.svm
        .get_pda(&[cassie::ADMIN_CONFIG_SEED.as_bytes()], &cassie::ID)
}
pub fn question_pda(ctx: &AnchorContext, hash: &[u8; 32]) -> Pubkey {
    ctx.svm
        .get_pda(&[cassie::QUESTION_CONFIG_SEED.as_bytes(), hash.as_ref()], &cassie::ID)
}
pub fn outcome_pda(ctx: &AnchorContext, hash: &[u8; 32]) -> Pubkey {
    ctx.svm
        .get_pda(&[cassie::OUTCOME_SEED.as_bytes(), hash.as_ref()], &cassie::ID)
}
pub fn answer_pda(ctx: &AnchorContext, hash: &[u8; 32], proposer: &Pubkey) -> Pubkey {
    ctx.svm.get_pda(
        &[cassie::ANSWER_SEED.as_bytes(), hash.as_ref(), proposer.as_ref()],
        &cassie::ID,
    )
}
pub fn reputation_pda(ctx: &AnchorContext, wallet: &Pubkey) -> Pubkey {
    ctx.svm
        .get_pda(&[cassie::REPUTATION_SEED.as_bytes(), wallet.as_ref()], &cassie::ID)
}
pub fn dispute_pda(ctx: &AnchorContext, hash: &[u8; 32]) -> Pubkey {
    ctx.svm
        .get_pda(&[cassie::DISPUTE_SEED.as_bytes(), hash.as_ref()], &cassie::ID)
}
pub fn council_total_pda(ctx: &AnchorContext, hash: &[u8; 32]) -> Pubkey {
    ctx.svm
        .get_pda(&[cassie::COUNCIL_TOTAL_SEED.as_bytes(), hash.as_ref()], &cassie::ID)
}
pub fn council_vote_pda(ctx: &AnchorContext, hash: &[u8; 32], voter: &Pubkey) -> Pubkey {
    ctx.svm.get_pda(
        &[cassie::COUNCIL_VOTE_SEED.as_bytes(), hash.as_ref(), voter.as_ref()],
        &cassie::ID,
    )
}
pub fn ata(owner: &Pubkey) -> Pubkey {
    get_associated_token_address(owner, &cassie::USDC_PUBKEY)
}
/// The per-question reward pool: the question PDA's USDC ATA.
pub fn pool_ata(ctx: &AnchorContext, hash: &[u8; 32]) -> Pubkey {
    ata(&question_pda(ctx, hash))
}

// ---- world setup ----------------------------------------------------------

/// Fabricate the fixed USDC mint and bring a context up. Call once per test.
pub fn new_ctx() -> AnchorContext {
    let mut ctx = anchor_litesvm::AnchorLiteSVM::build_with_program_from_file(
        cassie::ID,
        "cassie",
        CASSIE_SO,
    );
    ctx.svm
        .fabricate_mint(&cassie::USDC_PUBKEY, TokenProgram::Spl, USDC_DECIMALS, 0);
    ctx.alias(cassie::USDC_PUBKEY, "USDC");
    ctx
}

/// A funded, aliased actor whose USDC ATA starts with `usdc`.
pub fn funded_actor(ctx: &mut AnchorContext, name: &str, usdc: u64) -> anchor_litesvm::Keypair {
    let kp = ctx.cast_actor(name);
    let a = ata(&kp.pubkey());
    ctx.svm
        .fabricate_token_account(&a, TokenProgram::Spl, &cassie::USDC_PUBKEY, &kp.pubkey(), usdc);
    ctx.alias_ata(&kp.pubkey(), &cassie::USDC_PUBKEY);
    kp
}

/// A treasury USDC account (no signer needed); aliased for the report.
pub fn treasury_account(ctx: &mut AnchorContext, name: &str) -> (Pubkey, Pubkey) {
    let owner = ctx.cast_account(name);
    let a = ata(&owner);
    ctx.svm
        .fabricate_token_account(&a, TokenProgram::Spl, &cassie::USDC_PUBKEY, &owner, 0);
    ctx.alias_ata(&owner, &cassie::USDC_PUBKEY);
    (owner, a)
}

// ---- instruction builders (verbs) ----------------------------------------

#[allow(clippy::too_many_arguments)]
pub fn init_config_ix(
    ctx: &AnchorContext,
    admin: &Pubkey,
    treasury: Pubkey,
    council: [Pubkey; 9],
    council_size: u8,
) -> Instruction {
    Instruction {
        program_id: cassie::ID,
        accounts: cassie::accounts::InitializeConfig {
            admin: *admin,
            config: config_pda(ctx),
            usdc_mint: cassie::USDC_PUBKEY,
            system_program: anchor_lang::system_program::ID,
            token_program: token_program_id(),
        }
        .to_account_metas(None),
        data: cassie::instruction::InitializeConfig {
            default_answer_window: ANSWER_WINDOW,
            default_council_window: COUNCIL_WINDOW,
            default_dispute_window: DISPUTE_WINDOW,
            divergence_bps: DIVERGENCE_BPS,
            min_bounty: 10,
            slash_bps: SLASH_BPS,
            treasury,
            treasury_bps: TREASURY_BPS,
            council_bps: COUNCIL_BPS,
            council,
            council_size,
        }
        .data(),
    }
}

pub fn ask_ix(ctx: &AnchorContext, questioner: &Pubkey, hash: [u8; 32], bounty: u64) -> Instruction {
    let question = question_pda(ctx, &hash);
    Instruction {
        program_id: cassie::ID,
        accounts: cassie::accounts::Ask {
            questioner: *questioner,
            config: config_pda(ctx),
            question,
            usdc_mint: cassie::USDC_PUBKEY,
            questioner_ata: ata(questioner),
            bounty_ata: ata(&question),
            token_program: token_program_id(),
            associated_token_program: spl_associated_token_account::ID,
            system_program: anchor_lang::system_program::ID,
        }
        .to_account_metas(None),
        data: cassie::instruction::Ask {
            hash,
            bounty,
            category: 0,
            metadata_uri: [0u8; 128],
            callback_program: Pubkey::default(),
            callback_discriminator: [0u8; 8],
        }
        .data(),
    }
}

pub fn propose_ix(
    ctx: &AnchorContext,
    proposer: &Pubkey,
    hash: [u8; 32],
    stake: u64,
    side: bool,
) -> Instruction {
    let question = question_pda(ctx, &hash);
    Instruction {
        program_id: cassie::ID,
        accounts: cassie::accounts::Propose {
            proposer: *proposer,
            question,
            config: config_pda(ctx),
            usdc_mint: cassie::USDC_PUBKEY,
            proposer_ata: ata(proposer),
            bond_ata: ata(&question),
            reputation: reputation_pda(ctx, proposer),
            answer: answer_pda(ctx, &hash, proposer),
            token_program: token_program_id(),
            system_program: anchor_lang::system_program::ID,
            associated_token_program: spl_associated_token_account::ID,
        }
        .to_account_metas(None),
        data: cassie::instruction::Propose { hash, stake, side }.data(),
    }
}

pub fn close_proposers_ix(ctx: &AnchorContext, cranker: &Pubkey, hash: [u8; 32]) -> Instruction {
    Instruction {
        program_id: cassie::ID,
        accounts: cassie::accounts::CloseProposer {
            cranker: *cranker,
            question: question_pda(ctx, &hash),
            config: config_pda(ctx),
            outcome: outcome_pda(ctx, &hash),
            system_program: anchor_lang::system_program::ID,
        }
        .to_account_metas(None),
        data: cassie::instruction::CloseProposers { hash }.data(),
    }
}

pub fn dispute_ix(
    ctx: &AnchorContext,
    disputer: &Pubkey,
    hash: [u8; 32],
    bond: u64,
    claimed_outcome: bool,
) -> Instruction {
    let question = question_pda(ctx, &hash);
    Instruction {
        program_id: cassie::ID,
        accounts: cassie::accounts::Dispute {
            disputer: *disputer,
            question,
            usdc_mint: cassie::USDC_PUBKEY,
            disputer_ata: ata(disputer),
            bond_ata: ata(&question),
            config: config_pda(ctx),
            outcome: outcome_pda(ctx, &hash),
            disputer_config: dispute_pda(ctx, &hash),
            reputation: reputation_pda(ctx, disputer),
            token_program: token_program_id(),
            system_program: anchor_lang::system_program::ID,
            associated_token_program: spl_associated_token_account::ID,
        }
        .to_account_metas(None),
        data: cassie::instruction::Dispute {
            hash,
            bond,
            claimed_outcome,
            reason_hash: [0u8; 128],
        }
        .data(),
    }
}

pub fn council_vote_ix(
    ctx: &AnchorContext,
    voter: &Pubkey,
    hash: [u8; 32],
    vote: bool,
    bond: u64,
) -> Instruction {
    let question = question_pda(ctx, &hash);
    Instruction {
        program_id: cassie::ID,
        accounts: cassie::accounts::Vote {
            voter: *voter,
            question,
            config: config_pda(ctx),
            usdc_mint: cassie::USDC_PUBKEY,
            council_total: council_total_pda(ctx, &hash),
            council_vote: council_vote_pda(ctx, &hash, voter),
            reputation: reputation_pda(ctx, voter),
            voter_ata: ata(voter),
            reward_pool: ata(&question),
            system_program: anchor_lang::system_program::ID,
            token_program: token_program_id(),
            associated_token_program: spl_associated_token_account::ID,
        }
        .to_account_metas(None),
        data: cassie::instruction::CouncilVote { hash, vote, bond }.data(),
    }
}

pub fn finalize_ix(ctx: &AnchorContext, cranker: &Pubkey, hash: [u8; 32]) -> Instruction {
    Instruction {
        program_id: cassie::ID,
        accounts: cassie::accounts::Finalize {
            cranker: *cranker,
            question: question_pda(ctx, &hash),
            config: config_pda(ctx),
            council_total: council_total_pda(ctx, &hash),
            outcome: outcome_pda(ctx, &hash),
        }
        .to_account_metas(None),
        data: cassie::instruction::FinalizeCouncil { hash }.data(),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn settle_ix(
    ctx: &AnchorContext,
    cranker: &Pubkey,
    hash: [u8; 32],
    treasury_ata: Pubkey,
    dispute: Option<Pubkey>,
    council_total: Option<Pubkey>,
) -> Instruction {
    Instruction {
        program_id: cassie::ID,
        accounts: cassie::accounts::Settle {
            cranker: *cranker,
            question: question_pda(ctx, &hash),
            config: config_pda(ctx),
            outcome: outcome_pda(ctx, &hash),
            usdc_mint: cassie::USDC_PUBKEY,
            pool_ata: pool_ata(ctx, &hash),
            treasury_ata,
            dispute,
            council_total,
            callback_program: None,
            token_program: token_program_id(),
        }
        .to_account_metas(None),
        data: cassie::instruction::SettleQuestion { hash }.data(),
    }
}

// ---- scene: a council-resolved, fully settled question -------------------

/// Everyone needed to reproduce the claim-authorization findings, plus the
/// addresses the theft references.
pub struct Scene {
    pub hash: [u8; 32],
    pub treasury_ata: Pubkey,
    pub admin: anchor_litesvm::Keypair,
    /// Honest YES answerer (slashed after the council overturns).
    pub honest: anchor_litesvm::Keypair,
    /// A prior participant (proposes YES, so they hold a Reputation account,
    /// the one prerequisite `claim_reward` puts on a caller).
    pub mallory: anchor_litesvm::Keypair,
    /// Bonds the NO side, wins at council, is owed bond + dispute reward.
    pub disputer: anchor_litesvm::Keypair,
    pub c1: anchor_litesvm::Keypair,
    pub c2: anchor_litesvm::Keypair,
}

/// Drive a question all the way to Settled via the council path: ask, two YES
/// answers, close (resolves YES), a NO dispute, two NO council votes, finalize
/// (overturns to NO), settle. After this returns, the disputer is owed
/// `6_250_000` and each council voter is owed `275_000`, none of it claimed.
pub fn drive_to_council_settled(ctx: &mut AnchorContext, hash: [u8; 32], bounty: u64) -> Scene {
    let admin = funded_actor(ctx, "admin", 0);
    let (treasury, treasury_ata) = treasury_account(ctx, "Treasury");
    let questioner = funded_actor(ctx, "Questioner", bounty);
    let honest = funded_actor(ctx, "Honest", MIN_STAKE);
    let mallory = funded_actor(ctx, "Mallory", MIN_STAKE);
    let disputer = funded_actor(ctx, "Disputer", MIN_DISPUTE_BOND);
    let c1 = funded_actor(ctx, "Council1", 0);
    let c2 = funded_actor(ctx, "Council2", 0);
    let c3 = ctx.cast_actor("Council3").pubkey();
    let mut council = [Pubkey::default(); 9];
    council[..3].copy_from_slice(&[c1.pubkey(), c2.pubkey(), c3]);

    let ix = init_config_ix(ctx, &admin.pubkey(), treasury, council, 3);
    ctx.tx(&[&admin]).ix(ix).send_ok();
    let ix = ask_ix(ctx, &questioner.pubkey(), hash, bounty);
    ctx.tx(&[&questioner]).ix(ix).send_ok();
    for kp in [&honest, &mallory] {
        let ix = propose_ix(ctx, &kp.pubkey(), hash, MIN_STAKE, true);
        ctx.tx(&[kp]).ix(ix).send_ok();
    }
    ctx.svm.advance_seconds(ANSWER_WINDOW + 1);
    let ix = close_proposers_ix(ctx, &admin.pubkey(), hash);
    ctx.tx(&[&admin]).ix(ix).send_ok();

    let ix = dispute_ix(ctx, &disputer.pubkey(), hash, MIN_DISPUTE_BOND, false);
    ctx.tx(&[&disputer]).ix(ix).send_ok();
    for kp in [&c1, &c2] {
        let ix = council_vote_ix(ctx, &kp.pubkey(), hash, false, 0);
        ctx.tx(&[kp]).ix(ix).send_ok();
    }
    ctx.svm.advance_seconds(COUNCIL_WINDOW + 1);
    let ix = finalize_ix(ctx, &admin.pubkey(), hash);
    ctx.tx(&[&admin]).ix(ix).send_ok();

    let ix = settle_ix(
        ctx,
        &admin.pubkey(),
        hash,
        treasury_ata,
        Some(dispute_pda(ctx, &hash)),
        Some(council_total_pda(ctx, &hash)),
    );
    ctx.tx(&[&admin]).ix(ix).send_ok();

    Scene { hash, treasury_ata, admin, honest, mallory, disputer, c1, c2 }
}

#[allow(clippy::too_many_arguments)]
pub fn claim_ix(
    ctx: &AnchorContext,
    claimer: &Pubkey,
    hash: [u8; 32],
    answer: Option<Pubkey>,
    dispute: Option<Pubkey>,
    council_vote: Option<Pubkey>,
) -> Instruction {
    Instruction {
        program_id: cassie::ID,
        accounts: cassie::accounts::ClaimReward {
            claimer: *claimer,
            question: question_pda(ctx, &hash),
            config: config_pda(ctx),
            outcome: outcome_pda(ctx, &hash),
            answer,
            dispute,
            council_vote,
            reputation: reputation_pda(ctx, claimer),
            usdc_mint: cassie::USDC_PUBKEY,
            pool_ata: pool_ata(ctx, &hash),
            claimer_ata: ata(claimer),
            token_program: token_program_id(),
        }
        .to_account_metas(None),
        data: cassie::instruction::ClaimReward { hash }.data(),
    }
}

//! Smoke test: prove the harness resolves, the `.so` loads, the fixed USDC
//! mint can be fabricated, and a hand-built Anchor instruction lands. Cassie
//! was not written with the framework's `Bundle` derives, so we build each
//! instruction from its generated `accounts` / `instruction` modules and feed
//! it through `Tx::ix`.

use anchor_litesvm::{
    AnchorLiteSVM, Instruction, Pubkey, Signer, TestHelpers, TokenFabrication, TokenProgram,
};
use anchor_lang::{InstructionData, ToAccountMetas};
use spl_associated_token_account::get_associated_token_address;

const CASSIE_SO: &str = "../../target/deploy/cassie.so";

fn token_program_id() -> Pubkey {
    TokenProgram::Spl.id()
}

#[test]
fn config_then_ask_round_trips() {
    let mut ctx = AnchorLiteSVM::build_with_program_from_file(cassie::ID, "cassie", CASSIE_SO);

    // The fixed mint every instruction pins via `address = USDC_PUBKEY`. There
    // is no keypair for this address, so we fabricate the mint account directly.
    ctx.svm
        .fabricate_mint(&cassie::USDC_PUBKEY, TokenProgram::Spl, 6, 0);

    let admin = ctx.cast_actor("admin");
    let treasury = ctx.cast_account("treasury");
    let questioner = ctx.cast_actor("questioner");

    // Council members (3 active, the rest default-filled to fill [Pubkey; 9]).
    let c1 = ctx.cast_actor("council:1").pubkey();
    let c2 = ctx.cast_actor("council:2").pubkey();
    let c3 = ctx.cast_actor("council:3").pubkey();
    let mut council = [Pubkey::default(); 9];
    council[0] = c1;
    council[1] = c2;
    council[2] = c3;

    let config = ctx.svm.get_pda(&[cassie::ADMIN_CONFIG_SEED.as_bytes()], &cassie::ID);

    // initialize_config
    let init = Instruction {
        program_id: cassie::ID,
        accounts: cassie::accounts::InitializeConfig {
            admin: admin.pubkey(),
            config,
            usdc_mint: cassie::USDC_PUBKEY,
            system_program: anchor_lang::system_program::ID,
            token_program: token_program_id(),
        }
        .to_account_metas(None),
        data: cassie::instruction::InitializeConfig {
            default_answer_window: 3_600,
            default_council_window: 86_400,
            default_dispute_window: 7_200,
            divergence_bps: 3_500,
            min_bounty: 10,
            slash_bps: 5_000,
            treasury,
            treasury_bps: 5,
            council_bps: 1_000,
            council,
            council_size: 3,
        }
        .data(),
    };
    ctx.tx(&[&admin]).ix(init).send_ok();

    let cfg: cassie::OracleConfig = ctx.load(&config);
    assert_eq!(cfg.admin, admin.pubkey());
    assert_eq!(cfg.divergence_bps, 3_500);
    assert_eq!(cfg.quorum, 2); // 3 * 2 / 3

    // Fund the questioner's USDC ATA so `ask` can move the bounty.
    let questioner_ata = get_associated_token_address(&questioner.pubkey(), &cassie::USDC_PUBKEY);
    ctx.svm.fabricate_token_account(
        &questioner_ata,
        TokenProgram::Spl,
        &cassie::USDC_PUBKEY,
        &questioner.pubkey(),
        1_000_000,
    );

    let hash = [7u8; 32];
    let question = ctx
        .svm
        .get_pda(&[cassie::QUESTION_CONFIG_SEED.as_bytes(), hash.as_ref()], &cassie::ID);
    let bounty_ata = get_associated_token_address(&question, &cassie::USDC_PUBKEY);

    let ask = Instruction {
        program_id: cassie::ID,
        accounts: cassie::accounts::Ask {
            questioner: questioner.pubkey(),
            config,
            question,
            usdc_mint: cassie::USDC_PUBKEY,
            questioner_ata,
            bounty_ata,
            token_program: token_program_id(),
            associated_token_program: spl_associated_token_account::ID,
            system_program: anchor_lang::system_program::ID,
        }
        .to_account_metas(None),
        data: cassie::instruction::Ask {
            hash,
            bounty: 500_000,
            category: 0,
            metadata_uri: [0u8; 128],
            callback_program: Pubkey::default(),
            callback_discriminator: [0u8; 8],
        }
        .data(),
    };
    ctx.tx(&[&questioner]).ix(ask).send_ok();

    let q: cassie::Question = ctx.load(&question);
    assert_eq!(q.bounty, 500_000);
    assert_eq!(q.creator, questioner.pubkey());
    assert_eq!(ctx.svm.token_balance(&bounty_ata), Some(500_000));
    assert_eq!(ctx.svm.token_balance(&questioner_ata), Some(500_000));
}

use anchor_lang::{
    prelude::{Clock, Pubkey},
    solana_program::{instruction::Instruction, program_pack::Pack, system_program},
    InstructionData, ToAccountMetas,
};
use anchor_spl::token::{spl_token, ID as TOKEN_PROGRAM_ID};
use core_staking::{
    accounts as stake_accounts,
    constants::{CONFIG_SEED, STAKE_SEED},
    instruction as stake_instruction,
};
use litesvm::{
    types::{FailedTransactionMetadata, TransactionMetadata},
    LiteSVM,
};
use mpl_core::{
    instructions::{CreateCollectionV1Builder, CreateV1Builder},
    types::{DataState, PluginType},
};
use solana_keypair::Keypair;
use solana_message::{Message, VersionedMessage};
use solana_signer::Signer;
use solana_transaction::versioned::VersionedTransaction;
use spl_associated_token_account_interface::{
    address::get_associated_token_address_with_program_id,
    instruction::create_associated_token_account,
};

const REWARD_RATE_PER_SECOND: u64 = 1_000_000;
const BURN_BONUS: u64 = 50_000_000;
const TOTAL_STAKED_ATTR: &str = "total_staked";

struct TestEnv {
    svm: LiteSVM,
    admin: Keypair,
    user: Keypair,
    collection: Keypair,
    reward_mint: Keypair,
    config: Pubkey,
}

fn setup() -> TestEnv {
    let mut svm = LiteSVM::new();

    let program_bytes = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../target/deploy/core_staking.so"
    ))
    .expect("run `anchor build` first so target/deploy/core_staking.so exists");
    svm.add_program(core_staking::ID, &program_bytes)
        .expect("load core_staking program");

    svm.add_program(mpl_core::ID, include_bytes!("fixtures/mpl_core.so"))
        .expect("load mpl-core program");

    let admin = Keypair::new();
    let user = Keypair::new();
    let collection = Keypair::new();
    let reward_mint = Keypair::new();

    svm.airdrop(&admin.pubkey(), 100_000_000_000).unwrap();
    svm.airdrop(&user.pubkey(), 10_000_000_000).unwrap();

    create_collection(&mut svm, &admin, &collection);

    let config = initialize_staking(
        &mut svm,
        &admin,
        &collection,
        &reward_mint,
        REWARD_RATE_PER_SECOND,
        BURN_BONUS,
    );

    initialize_collection(&mut svm, &admin, &collection, config);

    create_reward_ata(&mut svm, &admin, &user, &reward_mint.pubkey());

    TestEnv {
        svm,
        admin,
        user,
        collection,
        reward_mint,
        config,
    }
}

#[allow(clippy::result_large_err)]
fn send_tx(
    svm: &mut LiteSVM,
    ixs: &[Instruction],
    payer: &Pubkey,
    signers: &[&Keypair],
) -> Result<TransactionMetadata, FailedTransactionMetadata> {
    svm.expire_blockhash();
    let blockhash = svm.latest_blockhash();
    let msg = Message::new_with_blockhash(ixs, Some(payer), &blockhash);
    let tx = VersionedTransaction::try_new(VersionedMessage::Legacy(msg), signers).unwrap();
    svm.send_transaction(tx)
}

fn send_tx_ok(
    svm: &mut LiteSVM,
    ixs: &[Instruction],
    payer: &Pubkey,
    signers: &[&Keypair],
) -> TransactionMetadata {
    send_tx(svm, ixs, payer, signers).unwrap_or_else(|e| {
        panic!(
            "transaction failed: {:?}\nlogs:\n{}",
            e.err,
            e.meta.logs.join("\n")
        )
    })
}

fn anchor_ix<A: ToAccountMetas, D: InstructionData>(accounts: A, data: D) -> Instruction {
    Instruction {
        program_id: core_staking::ID,
        accounts: accounts.to_account_metas(None),
        data: data.data(),
    }
}

fn create_collection(svm: &mut LiteSVM, admin: &Keypair, collection: &Keypair) {
    let ix = CreateCollectionV1Builder::new()
        .collection(collection.pubkey())
        .update_authority(Some(admin.pubkey()))
        .payer(admin.pubkey())
        .system_program(system_program::ID)
        .name("Core Staking Test Collection".to_string())
        .uri("https://example.com/collection.json".to_string())
        .instruction();

    send_tx_ok(svm, &[ix], &admin.pubkey(), &[admin, collection]);
}

fn create_asset(
    svm: &mut LiteSVM,
    admin: &Keypair,
    collection: &Keypair,
    user: &Keypair,
    name: &str,
) -> Keypair {
    let asset = Keypair::new();
    let ix = CreateV1Builder::new()
        .asset(asset.pubkey())
        .collection(Some(collection.pubkey()))
        .authority(Some(admin.pubkey()))
        .payer(admin.pubkey())
        .owner(Some(user.pubkey()))
        .system_program(system_program::ID)
        .data_state(DataState::AccountState)
        .name(name.to_string())
        .uri("https://example.com/asset.json".to_string())
        .instruction();

    send_tx_ok(svm, &[ix], &admin.pubkey(), &[admin, &asset]);
    asset
}

fn initialize_staking(
    svm: &mut LiteSVM,
    admin: &Keypair,
    collection: &Keypair,
    reward_mint: &Keypair,
    reward_rate_per_second: u64,
    burn_bonus: u64,
) -> Pubkey {
    let (config, _) = Pubkey::find_program_address(&[CONFIG_SEED], &core_staking::ID);
    let ix = anchor_ix(
        stake_accounts::Initialize {
            admin: admin.pubkey(),
            config,
            collection: collection.pubkey(),
            reward_mint: reward_mint.pubkey(),
            token_program: TOKEN_PROGRAM_ID,
            system_program: system_program::ID,
        },
        stake_instruction::Initialize {
            reward_rate_per_second,
            burn_bonus,
        },
    );

    send_tx_ok(svm, &[ix], &admin.pubkey(), &[admin, reward_mint]);
    config
}

fn initialize_collection(svm: &mut LiteSVM, admin: &Keypair, collection: &Keypair, config: Pubkey) {
    let ix = anchor_ix(
        stake_accounts::InitializeCollection {
            admin: admin.pubkey(),
            config,
            collection: collection.pubkey(),
            mpl_core_program: mpl_core::ID,
            system_program: system_program::ID,
        },
        stake_instruction::InitializeCollection {},
    );

    send_tx_ok(svm, &[ix], &admin.pubkey(), &[admin]);
}

fn create_reward_ata(
    svm: &mut LiteSVM,
    payer: &Keypair,
    user: &Keypair,
    reward_mint: &Pubkey,
) -> Pubkey {
    let ata = get_associated_token_address_with_program_id(
        &user.pubkey(),
        reward_mint,
        &TOKEN_PROGRAM_ID,
    );
    let ix = create_associated_token_account(
        &payer.pubkey(),
        &user.pubkey(),
        reward_mint,
        &TOKEN_PROGRAM_ID,
    );
    send_tx_ok(svm, &[ix], &payer.pubkey(), &[payer]);
    ata
}

fn stake_account_pda(asset: &Pubkey) -> Pubkey {
    Pubkey::find_program_address(&[STAKE_SEED, asset.as_ref()], &core_staking::ID).0
}

fn stake(env: &mut TestEnv, asset: &Keypair) {
    let stake_account = stake_account_pda(&asset.pubkey());
    let ix = anchor_ix(
        stake_accounts::Stake {
            owner: env.user.pubkey(),
            config: env.config,
            asset: asset.pubkey(),
            collection: env.collection.pubkey(),
            stake_account,
            mpl_core_program: mpl_core::ID,
            system_program: system_program::ID,
        },
        stake_instruction::Stake {},
    );
    send_tx_ok(&mut env.svm, &[ix], &env.user.pubkey(), &[&env.user]);
}

fn claim(env: &mut TestEnv, asset: &Keypair) {
    let user_ata = get_associated_token_address_with_program_id(
        &env.user.pubkey(),
        &env.reward_mint.pubkey(),
        &TOKEN_PROGRAM_ID,
    );
    let ix = anchor_ix(
        stake_accounts::ClaimRewards {
            owner: env.user.pubkey(),
            config: env.config,
            stake_account: stake_account_pda(&asset.pubkey()),
            collection: env.collection.pubkey(),
            reward_mint: env.reward_mint.pubkey(),
            user_reward_ata: user_ata,
            token_program: TOKEN_PROGRAM_ID,
        },
        stake_instruction::ClaimRewards {},
    );
    send_tx_ok(&mut env.svm, &[ix], &env.user.pubkey(), &[&env.user]);
}

fn unstake(env: &mut TestEnv, asset: &Keypair) {
    let user_ata = get_associated_token_address_with_program_id(
        &env.user.pubkey(),
        &env.reward_mint.pubkey(),
        &TOKEN_PROGRAM_ID,
    );
    let ix = anchor_ix(
        stake_accounts::Unstake {
            owner: env.user.pubkey(),
            config: env.config,
            asset: asset.pubkey(),
            collection: env.collection.pubkey(),
            stake_account: stake_account_pda(&asset.pubkey()),
            reward_mint: env.reward_mint.pubkey(),
            user_reward_ata: user_ata,
            mpl_core_program: mpl_core::ID,
            token_program: TOKEN_PROGRAM_ID,
            system_program: system_program::ID,
        },
        stake_instruction::Unstake {},
    );
    send_tx_ok(&mut env.svm, &[ix], &env.user.pubkey(), &[&env.user]);
}

fn burn(env: &mut TestEnv, asset: &Keypair) {
    let user_ata = get_associated_token_address_with_program_id(
        &env.user.pubkey(),
        &env.reward_mint.pubkey(),
        &TOKEN_PROGRAM_ID,
    );
    let ix = anchor_ix(
        stake_accounts::BurnStakedNft {
            owner: env.user.pubkey(),
            config: env.config,
            asset: asset.pubkey(),
            collection: env.collection.pubkey(),
            stake_account: stake_account_pda(&asset.pubkey()),
            reward_mint: env.reward_mint.pubkey(),
            user_reward_ata: user_ata,
            mpl_core_program: mpl_core::ID,
            token_program: TOKEN_PROGRAM_ID,
            system_program: system_program::ID,
        },
        stake_instruction::BurnStakedNft {},
    );
    send_tx_ok(&mut env.svm, &[ix], &env.user.pubkey(), &[&env.user]);
}

fn warp_clock(svm: &mut LiteSVM, seconds: i64) {
    let mut clock: Clock = svm.get_sysvar();
    clock.unix_timestamp += seconds;
    svm.set_sysvar(&clock);
}

fn total_staked(svm: &LiteSVM, collection: &Pubkey) -> u64 {
    let account = svm.get_account(collection).expect("collection account");
    let collection = mpl_core::Collection::from_bytes(&account.data).expect("parse collection");
    let attributes = collection
        .plugin_list
        .attributes
        .expect("collection attributes plugin");
    attributes
        .attributes
        .attribute_list
        .iter()
        .find(|attribute| attribute.key == TOTAL_STAKED_ATTR)
        .expect("total_staked attribute")
        .value
        .parse()
        .expect("numeric total_staked")
}

/// Core burns leave a one-byte uninitialized account behind rather than fully
/// closing the account, so "destroyed" means the asset data is uninitialized.
fn asset_burned(svm: &LiteSVM, asset: &Pubkey) -> bool {
    match svm.get_account(asset) {
        Some(account) => account.data.len() == 1 && account.data[0] == 0,
        None => true,
    }
}

fn asset_frozen(svm: &LiteSVM, asset: &Pubkey) -> bool {
    let account = svm.get_account(asset).expect("asset account");
    let asset = mpl_core::Asset::from_bytes(&account.data).expect("parse asset");
    asset
        .plugin_list
        .freeze_delegate
        .expect("freeze delegate")
        .freeze_delegate
        .frozen
}

fn asset_has_plugin(svm: &LiteSVM, asset: &Pubkey, plugin_type: PluginType) -> bool {
    let account = svm.get_account(asset).expect("asset account");
    let asset = mpl_core::Asset::from_bytes(&account.data).expect("parse asset");
    match plugin_type {
        PluginType::FreezeDelegate => asset.plugin_list.freeze_delegate.is_some(),
        PluginType::BurnDelegate => asset.plugin_list.burn_delegate.is_some(),
        _ => false,
    }
}

fn token_balance(svm: &LiteSVM, account: &Pubkey) -> u64 {
    let account = svm.get_account(account).expect("token account");
    spl_token::state::Account::unpack(&account.data)
        .expect("parse token account")
        .amount
}

#[test]
fn test_stake_claim_without_unstaking_then_unstake() {
    let mut env = setup();
    let asset = create_asset(
        &mut env.svm,
        &env.admin,
        &env.collection,
        &env.user,
        "Asset #1",
    );
    let user_ata = get_associated_token_address_with_program_id(
        &env.user.pubkey(),
        &env.reward_mint.pubkey(),
        &TOKEN_PROGRAM_ID,
    );

    stake(&mut env, &asset);

    assert_eq!(total_staked(&env.svm, &env.collection.pubkey()), 1);
    assert!(asset_frozen(&env.svm, &asset.pubkey()));
    assert!(asset_has_plugin(
        &env.svm,
        &asset.pubkey(),
        PluginType::FreezeDelegate
    ));
    assert!(asset_has_plugin(
        &env.svm,
        &asset.pubkey(),
        PluginType::BurnDelegate
    ));
    assert!(env
        .svm
        .get_account(&stake_account_pda(&asset.pubkey()))
        .is_some());

    // Claim without unstaking: NFT remains staked and frozen.
    warp_clock(&mut env.svm, 100);
    claim(&mut env, &asset);

    assert_eq!(
        token_balance(&env.svm, &user_ata),
        100 * REWARD_RATE_PER_SECOND
    );
    assert_eq!(total_staked(&env.svm, &env.collection.pubkey()), 1);
    assert!(asset_frozen(&env.svm, &asset.pubkey()));
    assert!(env
        .svm
        .get_account(&stake_account_pda(&asset.pubkey()))
        .is_some());

    // A second claim only pays the newly accrued interval.
    warp_clock(&mut env.svm, 25);
    claim(&mut env, &asset);
    assert_eq!(
        token_balance(&env.svm, &user_ata),
        125 * REWARD_RATE_PER_SECOND
    );

    // Unstake pays the remaining interval, unfreezes and cleans up plugins.
    warp_clock(&mut env.svm, 50);
    unstake(&mut env, &asset);

    assert_eq!(
        token_balance(&env.svm, &user_ata),
        175 * REWARD_RATE_PER_SECOND
    );
    assert_eq!(total_staked(&env.svm, &env.collection.pubkey()), 0);
    assert!(!asset_has_plugin(
        &env.svm,
        &asset.pubkey(),
        PluginType::FreezeDelegate
    ));
    assert!(!asset_has_plugin(
        &env.svm,
        &asset.pubkey(),
        PluginType::BurnDelegate
    ));
    assert!(env
        .svm
        .get_account(&stake_account_pda(&asset.pubkey()))
        .is_none());
    assert!(env.svm.get_account(&asset.pubkey()).is_some());
}

#[test]
fn test_burn_staked_nft_pays_bonus_and_destroys_asset() {
    let mut env = setup();
    let asset = create_asset(
        &mut env.svm,
        &env.admin,
        &env.collection,
        &env.user,
        "Asset #2",
    );
    let user_ata = get_associated_token_address_with_program_id(
        &env.user.pubkey(),
        &env.reward_mint.pubkey(),
        &TOKEN_PROGRAM_ID,
    );

    stake(&mut env, &asset);
    assert_eq!(total_staked(&env.svm, &env.collection.pubkey()), 1);

    warp_clock(&mut env.svm, 10);
    burn(&mut env, &asset);

    assert_eq!(
        token_balance(&env.svm, &user_ata),
        10 * REWARD_RATE_PER_SECOND + BURN_BONUS
    );
    assert_eq!(total_staked(&env.svm, &env.collection.pubkey()), 0);
    assert!(asset_burned(&env.svm, &asset.pubkey()));
    assert!(env
        .svm
        .get_account(&stake_account_pda(&asset.pubkey()))
        .is_none());

    // The stake account is gone, so the same NFT cannot be burned twice.
    let second_burn = anchor_ix(
        stake_accounts::BurnStakedNft {
            owner: env.user.pubkey(),
            config: env.config,
            asset: asset.pubkey(),
            collection: env.collection.pubkey(),
            stake_account: stake_account_pda(&asset.pubkey()),
            reward_mint: env.reward_mint.pubkey(),
            user_reward_ata: user_ata,
            mpl_core_program: mpl_core::ID,
            token_program: TOKEN_PROGRAM_ID,
            system_program: system_program::ID,
        },
        stake_instruction::BurnStakedNft {},
    );
    assert!(send_tx(
        &mut env.svm,
        &[second_burn],
        &env.user.pubkey(),
        &[&env.user]
    )
    .is_err());
}

#[test]
fn test_only_asset_owner_can_stake() {
    let mut env = setup();
    let asset = create_asset(
        &mut env.svm,
        &env.admin,
        &env.collection,
        &env.user,
        "Asset #3",
    );
    let attacker = Keypair::new();
    env.svm.airdrop(&attacker.pubkey(), 10_000_000_000).unwrap();

    let ix = anchor_ix(
        stake_accounts::Stake {
            owner: attacker.pubkey(),
            config: env.config,
            asset: asset.pubkey(),
            collection: env.collection.pubkey(),
            stake_account: stake_account_pda(&asset.pubkey()),
            mpl_core_program: mpl_core::ID,
            system_program: system_program::ID,
        },
        stake_instruction::Stake {},
    );

    assert!(send_tx(&mut env.svm, &[ix], &attacker.pubkey(), &[&attacker]).is_err());
    assert_eq!(total_staked(&env.svm, &env.collection.pubkey()), 0);
}

#[test]
fn test_cannot_claim_or_unstake_for_someone_else() {
    let mut env = setup();
    let asset = create_asset(
        &mut env.svm,
        &env.admin,
        &env.collection,
        &env.user,
        "Asset #4",
    );
    let attacker = Keypair::new();
    env.svm.airdrop(&attacker.pubkey(), 10_000_000_000).unwrap();

    stake(&mut env, &asset);
    warp_clock(&mut env.svm, 10);

    let user_ata = get_associated_token_address_with_program_id(
        &env.user.pubkey(),
        &env.reward_mint.pubkey(),
        &TOKEN_PROGRAM_ID,
    );

    let claim_ix = anchor_ix(
        stake_accounts::ClaimRewards {
            owner: attacker.pubkey(),
            config: env.config,
            stake_account: stake_account_pda(&asset.pubkey()),
            collection: env.collection.pubkey(),
            reward_mint: env.reward_mint.pubkey(),
            user_reward_ata: user_ata,
            token_program: TOKEN_PROGRAM_ID,
        },
        stake_instruction::ClaimRewards {},
    );
    assert!(send_tx(&mut env.svm, &[claim_ix], &attacker.pubkey(), &[&attacker]).is_err());

    let burn_ix = anchor_ix(
        stake_accounts::BurnStakedNft {
            owner: attacker.pubkey(),
            config: env.config,
            asset: asset.pubkey(),
            collection: env.collection.pubkey(),
            stake_account: stake_account_pda(&asset.pubkey()),
            reward_mint: env.reward_mint.pubkey(),
            user_reward_ata: user_ata,
            mpl_core_program: mpl_core::ID,
            token_program: TOKEN_PROGRAM_ID,
            system_program: system_program::ID,
        },
        stake_instruction::BurnStakedNft {},
    );
    assert!(send_tx(&mut env.svm, &[burn_ix], &attacker.pubkey(), &[&attacker]).is_err());

    // The real owner can still burn their own staked NFT.
    burn(&mut env, &asset);
    assert!(asset_burned(&env.svm, &asset.pubkey()));
    assert_eq!(total_staked(&env.svm, &env.collection.pubkey()), 0);
}

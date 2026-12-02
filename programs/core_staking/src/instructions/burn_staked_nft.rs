use anchor_lang::prelude::*;
use anchor_spl::token::{Mint, Token, TokenAccount};
use mpl_core::instructions::BurnV1CpiBuilder;

use crate::{
    constants::{CONFIG_SEED, STAKE_SEED},
    error::StakingError,
    state::{Config, StakeAccount, StakedNftBurned},
    utils::{
        accrued_reward, mint_reward_tokens, set_freeze_delegate, update_collection_total_staked,
    },
};

#[derive(Accounts)]
pub struct BurnStakedNft<'info> {
    #[account(mut)]
    pub owner: Signer<'info>,

    #[account(seeds = [CONFIG_SEED], bump = config.bump)]
    pub config: Box<Account<'info, Config>>,

    /// CHECK: Core asset account. Validated against the stake account and config.
    #[account(mut, owner = mpl_core::ID)]
    pub asset: UncheckedAccount<'info>,

    /// CHECK: Verified against `config.collection` and owned by the Core program.
    #[account(
        mut,
        owner = mpl_core::ID,
        constraint = collection.key() == config.collection @ StakingError::InvalidCollection
    )]
    pub collection: UncheckedAccount<'info>,

    #[account(
        mut,
        close = owner,
        seeds = [STAKE_SEED, asset.key().as_ref()],
        bump = stake_account.bump,
        has_one = owner @ StakingError::Unauthorized,
        has_one = asset @ StakingError::NotAssetOwner,
        has_one = collection @ StakingError::InvalidCollection
    )]
    pub stake_account: Box<Account<'info, StakeAccount>>,

    #[account(mut, address = config.reward_mint)]
    pub reward_mint: Box<Account<'info, Mint>>,

    #[account(
        mut,
        token::mint = config.reward_mint,
        token::authority = owner
    )]
    pub user_reward_ata: Box<Account<'info, TokenAccount>>,

    /// CHECK: Address checked below; must be the Core program.
    #[account(address = mpl_core::ID)]
    pub mpl_core_program: UncheckedAccount<'info>,

    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
}

pub fn handle_burn_staked_nft(ctx: Context<BurnStakedNft>) -> Result<()> {
    require!(
        ctx.accounts
            .reward_mint
            .mint_authority
            .contains(&ctx.accounts.config.key()),
        StakingError::InvalidRewardMintAuthority
    );

    let now = Clock::get()?.unix_timestamp;
    let accrued = accrued_reward(
        ctx.accounts.config.reward_rate_per_second,
        ctx.accounts.stake_account.last_claim_at,
        now,
    )?;

    let burn_bonus = ctx.accounts.config.burn_bonus;
    let total_reward = accrued
        .checked_add(burn_bonus)
        .ok_or_else(|| error!(StakingError::RewardOverflow))?;

    // Pay accrued rewards plus the one-time burn bonus before destroying the NFT.
    mint_reward_tokens(
        &ctx.accounts.token_program.to_account_info(),
        &ctx.accounts.reward_mint.to_account_info(),
        &ctx.accounts.user_reward_ata.to_account_info(),
        &ctx.accounts.config.to_account_info(),
        total_reward,
        ctx.accounts.config.bump,
    )?;

    let config = ctx.accounts.config.to_account_info();
    let asset = ctx.accounts.asset.to_account_info();
    let collection = ctx.accounts.collection.to_account_info();
    let owner = ctx.accounts.owner.to_account_info();
    let mpl_core_program = ctx.accounts.mpl_core_program.to_account_info();
    let system_program = ctx.accounts.system_program.to_account_info();
    let config_bump = ctx.accounts.config.bump;

    // A frozen FreezeDelegate rejects the burn lifecycle event even when an
    // approving BurnDelegate is present, so unfreeze the asset first.
    set_freeze_delegate(
        &asset,
        &collection,
        &owner,
        &owner,
        &config,
        &mpl_core_program,
        &system_program,
        config_bump,
        false,
    )?;

    // Collection-level stat: a burned staked NFT is no longer staked.
    update_collection_total_staked(
        &config,
        &collection,
        &owner,
        &mpl_core_program,
        &system_program,
        config_bump,
        -1,
    )?;

    // The BurnDelegate plugin was installed with the config PDA as authority on
    // stake, so the program can burn the unfrozen asset on the owner's behalf.
    let bump = [config_bump];
    let seeds: &[&[u8]] = &[CONFIG_SEED, &bump];

    BurnV1CpiBuilder::new(&mpl_core_program)
        .asset(&asset)
        .collection(Some(&collection))
        .payer(&owner)
        .authority(Some(&config))
        .system_program(Some(&system_program))
        .invoke_signed(&[seeds])?;

    emit!(StakedNftBurned {
        owner: ctx.accounts.owner.key(),
        asset: ctx.accounts.asset.key(),
        collection: ctx.accounts.collection.key(),
        rewards_paid: accrued,
        burn_bonus,
    });

    Ok(())
}

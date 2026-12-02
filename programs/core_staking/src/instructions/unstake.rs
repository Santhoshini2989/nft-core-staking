use anchor_lang::prelude::*;
use anchor_spl::token::{Mint, Token, TokenAccount};
use mpl_core::types::PluginType;

use crate::{
    constants::{CONFIG_SEED, STAKE_SEED},
    error::StakingError,
    state::{Config, StakeAccount, Unstaked},
    utils::{
        accrued_reward, mint_reward_tokens, remove_asset_plugin_if_present, set_freeze_delegate,
        update_collection_total_staked,
    },
};

#[derive(Accounts)]
pub struct Unstake<'info> {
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

pub fn handle_unstake(ctx: Context<Unstake>) -> Result<()> {
    require!(
        ctx.accounts
            .reward_mint
            .mint_authority
            .contains(&ctx.accounts.config.key()),
        StakingError::InvalidRewardMintAuthority
    );

    let now = Clock::get()?.unix_timestamp;
    let amount = accrued_reward(
        ctx.accounts.config.reward_rate_per_second,
        ctx.accounts.stake_account.last_claim_at,
        now,
    )?;

    mint_reward_tokens(
        &ctx.accounts.token_program.to_account_info(),
        &ctx.accounts.reward_mint.to_account_info(),
        &ctx.accounts.user_reward_ata.to_account_info(),
        &ctx.accounts.config.to_account_info(),
        amount,
        ctx.accounts.config.bump,
    )?;

    let config = ctx.accounts.config.to_account_info();
    let asset = ctx.accounts.asset.to_account_info();
    let collection = ctx.accounts.collection.to_account_info();
    let owner = ctx.accounts.owner.to_account_info();
    let mpl_core_program = ctx.accounts.mpl_core_program.to_account_info();
    let system_program = ctx.accounts.system_program.to_account_info();
    let config_bump = ctx.accounts.config.bump;

    // Unfreeze first, then remove the temporary staking plugins.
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

    remove_asset_plugin_if_present(
        &asset,
        &collection,
        &owner,
        &owner,
        &config,
        &mpl_core_program,
        &system_program,
        PluginType::BurnDelegate,
    )?;

    remove_asset_plugin_if_present(
        &asset,
        &collection,
        &owner,
        &owner,
        &config,
        &mpl_core_program,
        &system_program,
        PluginType::FreezeDelegate,
    )?;

    // Collection-level stat: total_staked -= 1.
    update_collection_total_staked(
        &config,
        &collection,
        &owner,
        &mpl_core_program,
        &system_program,
        config_bump,
        -1,
    )?;

    emit!(Unstaked {
        owner: ctx.accounts.owner.key(),
        asset: ctx.accounts.asset.key(),
        collection: ctx.accounts.collection.key(),
        rewards_paid: amount,
    });

    Ok(())
}

use anchor_lang::prelude::*;

use crate::{
    constants::{CONFIG_SEED, STAKE_SEED},
    error::StakingError,
    state::{Config, StakeAccount, Staked},
    utils::{
        ensure_burn_delegate, set_freeze_delegate, update_collection_total_staked, validate_asset,
    },
};

#[derive(Accounts)]
pub struct Stake<'info> {
    #[account(mut)]
    pub owner: Signer<'info>,

    #[account(seeds = [CONFIG_SEED], bump = config.bump)]
    pub config: Box<Account<'info, Config>>,

    /// CHECK: Core asset account. Ownership and collection membership are checked
    /// in the handler; the Core program also validates the collection on CPI.
    #[account(mut, owner = mpl_core::ID)]
    pub asset: UncheckedAccount<'info>,

    /// CHECK: Verified against `config.collection` and owned by the Core program.
    #[account(mut, owner = mpl_core::ID)]
    pub collection: UncheckedAccount<'info>,

    #[account(
        init,
        payer = owner,
        space = 8 + StakeAccount::INIT_SPACE,
        seeds = [STAKE_SEED, asset.key().as_ref()],
        bump
    )]
    pub stake_account: Box<Account<'info, StakeAccount>>,

    /// CHECK: Address checked below; must be the Core program.
    #[account(address = mpl_core::ID)]
    pub mpl_core_program: UncheckedAccount<'info>,

    pub system_program: Program<'info, System>,
}

pub fn handle_stake(ctx: Context<Stake>) -> Result<()> {
    require_keys_eq!(
        ctx.accounts.collection.key(),
        ctx.accounts.config.collection,
        StakingError::InvalidCollection
    );

    validate_asset(
        &ctx.accounts.asset.to_account_info(),
        &ctx.accounts.owner.key(),
        &ctx.accounts.collection.key(),
    )?;

    let config = ctx.accounts.config.to_account_info();
    let asset = ctx.accounts.asset.to_account_info();
    let collection = ctx.accounts.collection.to_account_info();
    let owner = ctx.accounts.owner.to_account_info();
    let mpl_core_program = ctx.accounts.mpl_core_program.to_account_info();
    let system_program = ctx.accounts.system_program.to_account_info();
    let config_bump = ctx.accounts.config.bump;

    // Freeze the NFT and install a program-owned BurnDelegate. Both plugins are
    // owned by the config PDA so the user cannot move/burn the NFT while staked.
    set_freeze_delegate(
        &asset,
        &collection,
        &owner,
        &owner,
        &config,
        &mpl_core_program,
        &system_program,
        config_bump,
        true,
    )?;

    ensure_burn_delegate(
        &asset,
        &collection,
        &owner,
        &owner,
        &config,
        &mpl_core_program,
        &system_program,
    )?;

    // Collection-level stat: total_staked += 1.
    update_collection_total_staked(
        &config,
        &collection,
        &owner,
        &mpl_core_program,
        &system_program,
        config_bump,
        1,
    )?;

    let now = Clock::get()?.unix_timestamp;
    let stake_account = &mut ctx.accounts.stake_account;
    stake_account.owner = ctx.accounts.owner.key();
    stake_account.asset = ctx.accounts.asset.key();
    stake_account.collection = ctx.accounts.collection.key();
    stake_account.staked_at = now;
    stake_account.last_claim_at = now;
    stake_account.total_claimed = 0;
    stake_account.bump = ctx.bumps.stake_account;

    emit!(Staked {
        owner: stake_account.owner,
        asset: stake_account.asset,
        collection: stake_account.collection,
        staked_at: now,
    });

    Ok(())
}

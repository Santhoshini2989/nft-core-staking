use anchor_lang::prelude::*;
use anchor_spl::token::{Mint, Token, TokenAccount};

use crate::{
    constants::{CONFIG_SEED, STAKE_SEED},
    error::StakingError,
    state::{Config, RewardsClaimed, StakeAccount},
    utils::{accrued_reward, mint_reward_tokens},
};

#[derive(Accounts)]
pub struct ClaimRewards<'info> {
    #[account(mut)]
    pub owner: Signer<'info>,

    #[account(seeds = [CONFIG_SEED], bump = config.bump)]
    pub config: Box<Account<'info, Config>>,

    #[account(
        mut,
        seeds = [STAKE_SEED, stake_account.asset.as_ref()],
        bump = stake_account.bump,
        has_one = owner @ StakingError::Unauthorized,
        has_one = collection @ StakingError::InvalidCollection
    )]
    pub stake_account: Box<Account<'info, StakeAccount>>,

    /// CHECK: Core collection; must match the staked account/config.
    #[account(
        owner = mpl_core::ID,
        constraint = collection.key() == config.collection @ StakingError::InvalidCollection
    )]
    pub collection: UncheckedAccount<'info>,

    #[account(mut, address = config.reward_mint)]
    pub reward_mint: Box<Account<'info, Mint>>,

    #[account(
        mut,
        token::mint = config.reward_mint,
        token::authority = owner
    )]
    pub user_reward_ata: Box<Account<'info, TokenAccount>>,

    pub token_program: Program<'info, Token>,
}

pub fn handle_claim_rewards(ctx: Context<ClaimRewards>) -> Result<()> {
    require!(
        ctx.accounts
            .reward_mint
            .mint_authority
            .contains(&ctx.accounts.config.key()),
        StakingError::InvalidRewardMintAuthority
    );

    let now = Clock::get()?.unix_timestamp;
    let stake_account = &mut ctx.accounts.stake_account;
    let amount = accrued_reward(
        ctx.accounts.config.reward_rate_per_second,
        stake_account.last_claim_at,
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

    stake_account.last_claim_at = now;
    stake_account.total_claimed = stake_account
        .total_claimed
        .checked_add(amount)
        .ok_or_else(|| error!(StakingError::RewardOverflow))?;

    emit!(RewardsClaimed {
        owner: ctx.accounts.owner.key(),
        asset: stake_account.asset,
        amount,
        claimed_at: now,
    });

    Ok(())
}

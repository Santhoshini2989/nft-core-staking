use anchor_lang::prelude::*;
use anchor_spl::token::{Mint, Token};

use crate::{constants::*, state::Config};

#[derive(Accounts)]
pub struct Initialize<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,

    #[account(
        init,
        payer = admin,
        space = 8 + Config::INIT_SPACE,
        seeds = [CONFIG_SEED],
        bump
    )]
    pub config: Box<Account<'info, Config>>,

    /// CHECK: Must be a Core asset collection. Ownership is checked here and the
    /// actual collection/plugin validation happens when `initialize_collection`
    /// invokes the Core program.
    #[account(owner = mpl_core::ID)]
    pub collection: UncheckedAccount<'info>,

    /// Reward token mint. Created here so its mint authority can be the config PDA,
    /// which lets claim/unstake/burn mint rewards with program signer seeds.
    #[account(
        init,
        payer = admin,
        mint::decimals = REWARD_MINT_DECIMALS,
        mint::authority = config
    )]
    pub reward_mint: Box<Account<'info, Mint>>,

    pub token_program: Program<'info, Token>,
    pub system_program: Program<'info, System>,
}

pub fn handle_initialize(
    ctx: Context<Initialize>,
    reward_rate_per_second: u64,
    burn_bonus: u64,
) -> Result<()> {
    let config = &mut ctx.accounts.config;
    config.admin = ctx.accounts.admin.key();
    config.collection = ctx.accounts.collection.key();
    config.reward_mint = ctx.accounts.reward_mint.key();
    config.reward_rate_per_second = reward_rate_per_second;
    config.burn_bonus = burn_bonus;
    config.bump = ctx.bumps.config;

    Ok(())
}

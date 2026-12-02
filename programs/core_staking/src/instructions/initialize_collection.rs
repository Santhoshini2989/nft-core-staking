use anchor_lang::prelude::*;

use crate::{
    constants::CONFIG_SEED, error::StakingError, state::Config,
    utils::initialize_collection_attributes,
};

#[derive(Accounts)]
pub struct InitializeCollection<'info> {
    #[account(mut)]
    pub admin: Signer<'info>,

    #[account(
        seeds = [CONFIG_SEED],
        bump = config.bump,
        has_one = admin @ StakingError::Unauthorized
    )]
    pub config: Box<Account<'info, Config>>,

    /// CHECK: Core Collection account. The Core program validates that `admin`
    /// is the collection update authority when adding the plugin.
    #[account(
        mut,
        owner = mpl_core::ID,
        constraint = collection.key() == config.collection @ StakingError::InvalidCollection
    )]
    pub collection: UncheckedAccount<'info>,

    /// CHECK: Address checked below; must be the Core program.
    #[account(address = mpl_core::ID)]
    pub mpl_core_program: UncheckedAccount<'info>,

    pub system_program: Program<'info, System>,
}

pub fn handle_initialize_collection(ctx: Context<InitializeCollection>) -> Result<()> {
    initialize_collection_attributes(
        &ctx.accounts.admin.to_account_info(),
        &ctx.accounts.config.to_account_info(),
        &ctx.accounts.collection.to_account_info(),
        &ctx.accounts.mpl_core_program.to_account_info(),
        &ctx.accounts.system_program.to_account_info(),
    )
}

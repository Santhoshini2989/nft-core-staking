pub mod constants;
pub mod error;
pub mod instructions;
pub mod state;
pub mod utils;

use anchor_lang::prelude::*;

pub use constants::*;
pub use error::*;
pub use instructions::*;
pub use state::*;

declare_id!("13KJLSRAsZMSVwqrYvbcPSkgmJ9PWGH18649JzGivmD4");

#[program]
pub mod core_staking {
    use super::*;

    /// Create the global staking config and the program-controlled reward mint.
    pub fn initialize(
        ctx: Context<Initialize>,
        reward_rate_per_second: u64,
        burn_bonus: u64,
    ) -> Result<()> {
        crate::instructions::initialize::handle_initialize(ctx, reward_rate_per_second, burn_bonus)
    }

    /// Add the `total_staked` Attributes plugin to the configured Collection.
    /// Must be called once by the collection update authority after `initialize`.
    pub fn initialize_collection(ctx: Context<InitializeCollection>) -> Result<()> {
        crate::instructions::initialize_collection::handle_initialize_collection(ctx)
    }

    /// Stake a Core NFT. Freezes it, installs a program-owned BurnDelegate, and
    /// increments the collection's `total_staked` attribute.
    pub fn stake(ctx: Context<Stake>) -> Result<()> {
        crate::instructions::stake::handle_stake(ctx)
    }

    /// Claim accrued rewards without unstaking. The NFT stays staked and frozen.
    pub fn claim_rewards(ctx: Context<ClaimRewards>) -> Result<()> {
        crate::instructions::claim_rewards::handle_claim_rewards(ctx)
    }

    /// Unstake: pay any accrued rewards, unfreeze the NFT, remove staking plugins,
    /// and decrement `total_staked`.
    pub fn unstake(ctx: Context<Unstake>) -> Result<()> {
        crate::instructions::unstake::handle_unstake(ctx)
    }

    /// Burn a staked NFT through the BurnDelegate for accrued rewards plus a
    /// one-time bonus, and decrement `total_staked`.
    pub fn burn_staked_nft(ctx: Context<BurnStakedNft>) -> Result<()> {
        crate::instructions::burn_staked_nft::handle_burn_staked_nft(ctx)
    }
}

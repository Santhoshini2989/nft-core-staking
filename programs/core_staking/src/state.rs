use anchor_lang::prelude::*;

/// Global staking configuration. Also owns the reward mint and the collection
/// Attributes plugin (via `PluginAuthority::Address`), so the program can mint
/// rewards and update collection-level stats without an admin signature.
#[account]
#[derive(InitSpace)]
pub struct Config {
    pub admin: Pubkey,
    pub collection: Pubkey,
    pub reward_mint: Pubkey,
    /// Reward tokens accrued per second of staking.
    pub reward_rate_per_second: u64,
    /// One-time bonus paid on top of accrued rewards when a staked NFT is burned.
    pub burn_bonus: u64,
    pub bump: u8,
}

/// Per-NFT stake account. The PDA is derived from the asset address, so an NFT
/// can only have one active stake at a time.
#[account]
#[derive(InitSpace)]
pub struct StakeAccount {
    pub owner: Pubkey,
    pub asset: Pubkey,
    pub collection: Pubkey,
    pub staked_at: i64,
    pub last_claim_at: i64,
    pub total_claimed: u64,
    pub bump: u8,
}

#[event]
pub struct Staked {
    pub owner: Pubkey,
    pub asset: Pubkey,
    pub collection: Pubkey,
    pub staked_at: i64,
}

#[event]
pub struct RewardsClaimed {
    pub owner: Pubkey,
    pub asset: Pubkey,
    pub amount: u64,
    pub claimed_at: i64,
}

#[event]
pub struct Unstaked {
    pub owner: Pubkey,
    pub asset: Pubkey,
    pub collection: Pubkey,
    pub rewards_paid: u64,
}

#[event]
pub struct StakedNftBurned {
    pub owner: Pubkey,
    pub asset: Pubkey,
    pub collection: Pubkey,
    pub rewards_paid: u64,
    pub burn_bonus: u64,
}

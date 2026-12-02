use anchor_lang::prelude::*;

/// Seed for the global staking configuration PDA.
#[constant]
pub const CONFIG_SEED: &[u8] = b"config";

/// Seed for a per-asset stake account PDA.
#[constant]
pub const STAKE_SEED: &[u8] = b"stake";

/// Attribute stored on the Core Collection that tracks the number of staked NFTs.
pub const TOTAL_STAKED_ATTRIBUTE: &str = "total_staked";

/// Decimals used when the program creates its own reward mint.
pub const REWARD_MINT_DECIMALS: u8 = 6;

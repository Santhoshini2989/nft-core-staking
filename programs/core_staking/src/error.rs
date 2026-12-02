use anchor_lang::prelude::*;

#[error_code]
pub enum StakingError {
    #[msg("Only the staking config admin can perform this action")]
    Unauthorized,
    #[msg("The signer does not own the asset being staked")]
    NotAssetOwner,
    #[msg("The asset does not belong to the configured collection")]
    AssetNotInCollection,
    #[msg("The supplied collection does not match the configured collection")]
    InvalidCollection,
    #[msg("The asset is not frozen / the freeze delegate is in an unexpected state")]
    InvalidFreezeState,
    #[msg("A required Core plugin has an unexpected authority")]
    InvalidPluginAuthority,
    #[msg("The collection is missing the required Attributes plugin")]
    MissingCollectionAttributes,
    #[msg("The collection Attributes plugin is missing the total_staked attribute")]
    MissingTotalStakedAttribute,
    #[msg("The total_staked attribute is not a valid u64")]
    InvalidTotalStakedValue,
    #[msg("The collection total_staked counter would overflow or underflow")]
    TotalStakedOverflow,
    #[msg("The reward calculation overflowed")]
    RewardOverflow,
    #[msg("The reward mint authority is not the staking config PDA")]
    InvalidRewardMintAuthority,
    #[msg("Timestamps moved backwards while calculating rewards")]
    InvalidTimestamp,
}

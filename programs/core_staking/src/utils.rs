use anchor_lang::prelude::*;
use anchor_spl::token::{self, MintTo};
use mpl_core::{
    accounts::BaseAssetV1,
    fetch_asset_plugin, fetch_collection_plugin,
    instructions::{
        AddCollectionPluginV1CpiBuilder, AddPluginV1CpiBuilder, RemovePluginV1CpiBuilder,
        UpdateCollectionPluginV1CpiBuilder, UpdatePluginV1CpiBuilder,
    },
    types::{
        Attribute, Attributes, BurnDelegate, FreezeDelegate, Plugin, PluginAuthority, PluginType,
        UpdateAuthority,
    },
};

use crate::{constants::*, error::StakingError};

/// Ensure the asset is owned by `owner` and belongs to `collection`.
///
/// Core stores collection membership through the asset's update authority, so a
/// collection asset must have `UpdateAuthority::Collection(collection)`.
pub fn validate_asset(asset: &AccountInfo, owner: &Pubkey, collection: &Pubkey) -> Result<()> {
    let base = BaseAssetV1::from_bytes(&asset.data.borrow())
        .map_err(|_| error!(StakingError::AssetNotInCollection))?;

    require_keys_eq!(base.owner, *owner, StakingError::NotAssetOwner);
    require!(
        matches!(
            base.update_authority,
            UpdateAuthority::Collection(asset_collection) if asset_collection == *collection
        ),
        StakingError::AssetNotInCollection
    );

    Ok(())
}

/// Calculate rewards accrued between `last_claim_at` and `now`.
pub fn accrued_reward(rate_per_second: u64, last_claim_at: i64, now: i64) -> Result<u64> {
    require!(now >= last_claim_at, StakingError::InvalidTimestamp);

    let elapsed = (now - last_claim_at) as u64;
    rate_per_second
        .checked_mul(elapsed)
        .ok_or_else(|| error!(StakingError::RewardOverflow))
}

/// Mint reward tokens from the program-owned reward mint to a user's ATA.
pub fn mint_reward_tokens<'info>(
    token_program: &AccountInfo<'info>,
    reward_mint: &AccountInfo<'info>,
    destination: &AccountInfo<'info>,
    config: &AccountInfo<'info>,
    amount: u64,
    config_bump: u8,
) -> Result<()> {
    if amount == 0 {
        return Ok(());
    }

    let bump = [config_bump];
    let seeds: &[&[u8]] = &[CONFIG_SEED, &bump];

    token::mint_to(
        CpiContext::new_with_signer(
            token_program.key(),
            MintTo {
                mint: reward_mint.clone(),
                to: destination.clone(),
                authority: config.clone(),
            },
            &[seeds],
        ),
        amount,
    )
}

fn is_config_authority(authority: &PluginAuthority, config: &Pubkey) -> bool {
    matches!(
        authority,
        PluginAuthority::Address { address } if address == config
    )
}

/// Add (or update) the asset's FreezeDelegate so only this program can freeze it.
///
/// On stake the plugin is created with the config PDA as plugin authority. On
/// unstake the existing plugin is updated to `frozen = false`; a missing plugin
/// is treated as already unfrozen.
#[allow(clippy::too_many_arguments)]
pub fn set_freeze_delegate<'info>(
    asset: &AccountInfo<'info>,
    collection: &AccountInfo<'info>,
    payer: &AccountInfo<'info>,
    owner: &AccountInfo<'info>,
    config: &AccountInfo<'info>,
    mpl_core_program: &AccountInfo<'info>,
    system_program: &AccountInfo<'info>,
    config_bump: u8,
    frozen: bool,
) -> Result<()> {
    match fetch_asset_plugin::<FreezeDelegate>(asset, PluginType::FreezeDelegate) {
        Ok((authority, current, _)) => {
            require!(
                is_config_authority(&authority, config.key),
                StakingError::InvalidPluginAuthority
            );

            if current.frozen == frozen {
                return Ok(());
            }

            let bump = [config_bump];
            let seeds: &[&[u8]] = &[CONFIG_SEED, &bump];

            UpdatePluginV1CpiBuilder::new(mpl_core_program)
                .asset(asset)
                .collection(Some(collection))
                .payer(payer)
                .authority(Some(config))
                .system_program(system_program)
                .plugin(Plugin::FreezeDelegate(FreezeDelegate { frozen }))
                .invoke_signed(&[seeds])?;
        }
        Err(_) => {
            if !frozen {
                return Ok(());
            }

            AddPluginV1CpiBuilder::new(mpl_core_program)
                .asset(asset)
                .collection(Some(collection))
                .payer(payer)
                .authority(Some(owner))
                .system_program(system_program)
                .plugin(Plugin::FreezeDelegate(FreezeDelegate { frozen: true }))
                .init_authority(PluginAuthority::Address {
                    address: *config.key,
                })
                .invoke()?;
        }
    }

    Ok(())
}

/// Add a BurnDelegate owned by the staking config PDA. The delegate is what
/// allows `burn_staked_nft` to burn a frozen asset on the owner's behalf.
pub fn ensure_burn_delegate<'info>(
    asset: &AccountInfo<'info>,
    collection: &AccountInfo<'info>,
    payer: &AccountInfo<'info>,
    owner: &AccountInfo<'info>,
    config: &AccountInfo<'info>,
    mpl_core_program: &AccountInfo<'info>,
    system_program: &AccountInfo<'info>,
) -> Result<()> {
    match fetch_asset_plugin::<BurnDelegate>(asset, PluginType::BurnDelegate) {
        Ok((authority, _, _)) => {
            require!(
                is_config_authority(&authority, config.key),
                StakingError::InvalidPluginAuthority
            );
        }
        Err(_) => {
            AddPluginV1CpiBuilder::new(mpl_core_program)
                .asset(asset)
                .collection(Some(collection))
                .payer(payer)
                .authority(Some(owner))
                .system_program(system_program)
                .plugin(Plugin::BurnDelegate(BurnDelegate {}))
                .init_authority(PluginAuthority::Address {
                    address: *config.key,
                })
                .invoke()?;
        }
    }

    Ok(())
}

/// Remove a specific asset plugin if it exists. Used on unstake to restore the
/// asset to a clean state.
///
/// `FreezeDelegate` and `BurnDelegate` are owner-managed plugins, so Core only
/// approves their removal when the asset owner is the instruction authority
/// (the plugin's own authority is irrelevant for the removal check).
#[allow(clippy::too_many_arguments)]
pub fn remove_asset_plugin_if_present<'info>(
    asset: &AccountInfo<'info>,
    collection: &AccountInfo<'info>,
    payer: &AccountInfo<'info>,
    owner: &AccountInfo<'info>,
    config: &AccountInfo<'info>,
    mpl_core_program: &AccountInfo<'info>,
    system_program: &AccountInfo<'info>,
    plugin_type: PluginType,
) -> Result<()> {
    let plugin_authority = match plugin_type {
        PluginType::FreezeDelegate => {
            fetch_asset_plugin::<FreezeDelegate>(asset, PluginType::FreezeDelegate)
                .map(|(authority, _, _)| authority)
                .ok()
        }
        PluginType::BurnDelegate => {
            fetch_asset_plugin::<BurnDelegate>(asset, PluginType::BurnDelegate)
                .map(|(authority, _, _)| authority)
                .ok()
        }
        _ => None,
    };

    let Some(plugin_authority) = plugin_authority else {
        return Ok(());
    };

    require!(
        is_config_authority(&plugin_authority, config.key),
        StakingError::InvalidPluginAuthority
    );

    RemovePluginV1CpiBuilder::new(mpl_core_program)
        .asset(asset)
        .collection(Some(collection))
        .payer(payer)
        .authority(Some(owner))
        .system_program(system_program)
        .plugin_type(plugin_type)
        .invoke()?;

    Ok(())
}

/// Add the Attributes plugin to a Core Collection with a zeroed `total_staked`
/// counter. The config PDA becomes the plugin authority so future stake/unstake
/// instructions can update it.
pub fn initialize_collection_attributes<'info>(
    admin: &AccountInfo<'info>,
    config: &AccountInfo<'info>,
    collection: &AccountInfo<'info>,
    mpl_core_program: &AccountInfo<'info>,
    system_program: &AccountInfo<'info>,
) -> Result<()> {
    AddCollectionPluginV1CpiBuilder::new(mpl_core_program)
        .collection(collection)
        .payer(admin)
        .authority(Some(admin))
        .system_program(system_program)
        .plugin(Plugin::Attributes(Attributes {
            attribute_list: vec![Attribute {
                key: TOTAL_STAKED_ATTRIBUTE.to_string(),
                value: "0".to_string(),
            }],
        }))
        .init_authority(PluginAuthority::Address {
            address: *config.key,
        })
        .invoke()?;

    Ok(())
}

/// Increment/decrement the `total_staked` Attribute on the Collection plugin.
pub fn update_collection_total_staked<'info>(
    config: &AccountInfo<'info>,
    collection: &AccountInfo<'info>,
    payer: &AccountInfo<'info>,
    mpl_core_program: &AccountInfo<'info>,
    system_program: &AccountInfo<'info>,
    config_bump: u8,
    delta: i64,
) -> Result<()> {
    let (authority, mut attributes, _) =
        fetch_collection_plugin::<Attributes>(collection, PluginType::Attributes)
            .map_err(|_| error!(StakingError::MissingCollectionAttributes))?;

    require!(
        is_config_authority(&authority, config.key),
        StakingError::InvalidPluginAuthority
    );

    let attribute = attributes
        .attribute_list
        .iter_mut()
        .find(|attribute| attribute.key == TOTAL_STAKED_ATTRIBUTE)
        .ok_or_else(|| error!(StakingError::MissingTotalStakedAttribute))?;

    let current = attribute
        .value
        .parse::<u64>()
        .map_err(|_| error!(StakingError::InvalidTotalStakedValue))?;

    let next = if delta >= 0 {
        current.checked_add(delta as u64)
    } else {
        current.checked_sub(delta.unsigned_abs())
    }
    .ok_or_else(|| error!(StakingError::TotalStakedOverflow))?;

    attribute.value = next.to_string();

    let bump = [config_bump];
    let seeds: &[&[u8]] = &[CONFIG_SEED, &bump];

    UpdateCollectionPluginV1CpiBuilder::new(mpl_core_program)
        .collection(collection)
        .payer(payer)
        .authority(Some(config))
        .system_program(system_program)
        .plugin(Plugin::Attributes(attributes))
        .invoke_signed(&[seeds])?;

    Ok(())
}

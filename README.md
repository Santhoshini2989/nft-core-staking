# Core Staking

An Anchor program for staking [Metaplex Core](https://developers.metaplex.com/core) NFTs. It supports:

- **Claim without unstaking** — rewards are minted to the owner while the NFT stays staked and frozen.
- **Burn-to-earn** — a staked NFT can be burned through a Core `BurnDelegate`, paying accrued rewards plus a one-time bonus.
- **Collection-level stats** — the Collection's Core `Attributes` plugin stores a `total_staked` counter that is incremented on stake and decremented on unstake/burn.

Program ID: `13KJLSRAsZMSVwqrYvbcPSkgmJ9PWGH18649JzGivmD4`

## Requirements → implementation

| Requirement | Where it is implemented |
| --- | --- |
| `claim_rewards` mints to the user's ATA without unstaking | `src/instructions/claim_rewards.rs` |
| NFT remains staked and frozen after a claim | Claim only mints tokens and updates `last_claim_at`; freeze plugins are untouched |
| `burn_staked_nft` pays rewards + one-time bonus and burns the NFT | `src/instructions/burn_staked_nft.rs` |
| Burn uses Core `BurnDelegate` | `stake` installs a config-owned `BurnDelegate`; burn CPIs into Core `BurnV1` |
| Collection `total_staked` attribute | `src/instructions/initialize_collection.rs`, `src/utils.rs` (`update_collection_total_staked`) |
| Increment on stake / decrement on unstake | `src/instructions/stake.rs`, `src/instructions/unstake.rs`, `src/instructions/burn_staked_nft.rs` |

## Architecture

### PDAs

| Account | Seeds | Purpose |
| --- | --- | --- |
| `Config` | `["config"]` | Global admin, collection, reward mint, reward rate, burn bonus. Also the reward mint authority and the authority of the staking Core plugins. |
| `StakeAccount` | `["stake", asset]` | One per staked asset. Stores owner, timestamps, claimed total, and bump. |

### Core plugins

On **stake**, the program installs two asset plugins:

- `FreezeDelegate { frozen: true }` with the config PDA as plugin authority — prevents transfers while staked.
- `BurnDelegate` with the config PDA as plugin authority — lets the program burn the asset on the owner's behalf.

On **unstake**, the program:

1. Updates `FreezeDelegate` to `frozen = false` (config authority).
2. Removes `BurnDelegate` and `FreezeDelegate` (asset owner authority — Core owner-managed plugins require the owner to approve removal).
3. Decrements `total_staked` and closes the `StakeAccount`.

On **burn**, the program:

1. Mints accrued rewards plus `burn_bonus`.
2. Unfreezes the asset, because a frozen `FreezeDelegate` rejects Core's burn lifecycle event even when a `BurnDelegate` approves.
3. Decrements `total_staked`, then burns via `BurnV1` with the config PDA as signer.

Core leaves a one-byte uninitialized account after a burn rather than fully closing the account; the collection counter and the closed `StakeAccount` prevent repeat claims.

### Collection attributes

`initialize_collection` adds an `Attributes` plugin to the configured Collection:

```text
total_staked = "0"
```

The plugin authority is the config PDA, so the program updates it without an admin signature. The counter is read, checked for overflow/underflow, and written back through `UpdateCollectionPluginV1`.

## Instructions

| Instruction | Signer | Description |
| --- | --- | --- |
| `initialize(reward_rate_per_second, burn_bonus)` | admin | Creates `Config` and a program-controlled SPL reward mint (6 decimals, config PDA as mint authority). |
| `initialize_collection()` | admin | Adds the `total_staked` Attributes plugin to the configured Collection. The admin must be the Collection update authority. |
| `stake()` | asset owner | Validates ownership/collection membership, freezes the asset, installs `BurnDelegate`, increments `total_staked`, and creates the stake PDA. |
| `claim_rewards()` | asset owner | Mints `reward_rate_per_second * elapsed` to the owner's reward ATA. The NFT stays staked. |
| `unstake()` | asset owner | Pays remaining rewards, unfreezes, removes staking plugins, decrements `total_staked`, and closes the stake PDA. |
| `burn_staked_nft()` | asset owner | Pays remaining rewards + `burn_bonus`, unfreezes, decrements `total_staked`, and burns the asset via `BurnDelegate`. |

All reward-minting paths verify that the reward mint's authority is still the config PDA. Stake accounts bind `owner`, `asset`, and `collection`, and the program checks asset ownership plus `UpdateAuthority::Collection(collection)` before staking.

## Project layout

```text
programs/core_staking/
├── src/
│   ├── instructions/       # initialize, stake, claim, unstake, burn
│   ├── state.rs            # Config, StakeAccount, events
│   ├── utils.rs            # Core CPIs, reward minting, collection stats
│   ├── constants.rs
│   ├── error.rs
│   └── lib.rs
└── tests/
    ├── staking_lifecycle.rs
    └── fixtures/mpl_core.so
```

## Prerequisites

- Rust `1.89.0` (see `rust-toolchain.toml`)
- [Anchor](https://www.anchor-lang.com/) 1.2.2
- Solana CLI (only needed to re-fetch the Core program fixture)

## Build

```bash
anchor build
```

This produces:

- `target/deploy/core_staking.so`
- `target/idl/core_staking.json`
- `target/types/core_staking.ts`

## Test

The integration tests use [LiteSVM](https://github.com/LiteSVM/litesvm) and call the program instructions directly. They load:

- the compiled program from `target/deploy/core_staking.so`
- a mainnet build of the Metaplex Core program from `tests/fixtures/mpl_core.so`

Run `anchor build` first so the `.so` is current, then:

```bash
cargo test -p core_staking --test staking_lifecycle -- --nocapture
```

Or simply:

```bash
anchor test
```

The fixture is checked in. To refresh it from mainnet:

```bash
./scripts/fetch_mpl_core.sh
```

Tests cover:

1. Stake → claim twice without unstaking → unstake with reward accounting, freeze state, plugin cleanup, and `total_staked`.
2. Stake → burn: reward + bonus payout, asset destruction, counter decrement, and prevention of a second burn.
3. Only the asset owner can stake.
4. A third party cannot claim, unstake, or burn someone else's staked NFT; the real owner still can.

## Test screenshot

![Passing LiteSVM test suite](docs/test-results.png)


## Deploy

```bash
anchor build
anchor deploy
```

After deployment:

1. Create/choose a Core Collection.
2. Call `initialize` with the reward rate and burn bonus.
3. Call `initialize_collection` as the Collection update authority.
4. Create the reward ATA for each user (or create it in the client before claiming).
5. Users stake with `stake`, claim with `claim_rewards`, and optionally burn with `burn_staked_nft`.

## Security notes

- The reward mint is program-owned and its authority is the config PDA; changing the mint authority makes reward instructions fail closed.
- `Config` has no update instruction, so reward rate, bonus, mint, and collection are immutable after initialization.
- Staked assets cannot be transferred because of the config-owned `FreezeDelegate`.
- Plugin authorities are checked before update/removal, so a pre-existing user-owned `FreezeDelegate`/`BurnDelegate` cannot be hijacked by the staking program.
- `StakeAccount` PDAs are keyed by asset, preventing duplicate stake records.
- Reward arithmetic uses checked math; `total_staked` updates use checked add/sub.

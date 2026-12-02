#!/usr/bin/env bash
set -euo pipefail

# Refresh the Metaplex Core program fixture used by the LiteSVM tests.
# Requires the Solana CLI and network access to mainnet-beta.

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
OUT_DIR="${REPO_ROOT}/programs/core_staking/tests/fixtures"
OUT_FILE="${OUT_DIR}/mpl_core.so"

if ! command -v solana >/dev/null 2>&1; then
  echo "error: solana CLI not found in PATH" >&2
  exit 1
fi

mkdir -p "${OUT_DIR}"
solana program dump \
  --url mainnet-beta \
  CoREENxT6tW1HoK8ypY1SxRMZTcVPm7R94rH4PZNhX7d \
  "${OUT_FILE}"

echo "wrote ${OUT_FILE}"

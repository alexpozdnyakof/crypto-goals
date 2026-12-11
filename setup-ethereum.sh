#!/usr/bin/env bash
# One-command setup of donation goals for Mastering Ethereum, 2nd Edition.
set -euo pipefail
cd "$(dirname "$0")"

BIN="./target/release/crypto-goals"
CONFIG="goals.ethereum.local.toml"
BOOK_DIR="${BOOK_DIR:-$HOME/dev/crypto-books/ethereumbook}"

if [ ! -x "$BIN" ]; then
    echo "Building crypto-goals (release)..."
    cargo build --release
fi

if [ ! -f "$CONFIG" ]; then
    echo "Missing $CONFIG" >&2
    exit 1
fi
mkdir -p "$BOOK_DIR"

cat <<'EOF'
=== Настройка целей донатов: Mastering Ethereum ===

1. Создай в Trust Wallet новый кошелёк (Add wallet, 12 слов) и сохрани сид офлайн.
2. Открой в новом кошельке вкладки Bitcoin и Ethereum и скопируй их адреса.
3. Вставь их ниже — утилита сверит, что нулевой индекс совпадает с Trust Wallet.
4. Затем введи 12 слов нового кошелька (ввод скрыт, никуда не сохраняется).

EOF

read -r -p "BTC-адрес нового кошелька (bc1q...): " VERIFY_BTC
read -r -p "EVM-адрес нового кошелька (0x...): " VERIFY_EVM
read -r -p "TRON-адрес (T..., Enter чтобы пропустить): " VERIFY_TRON
read -r -p "Solana-адрес (Enter чтобы пропустить): " VERIFY_SOL
read -r -p "TON-адрес (UQ..., Enter чтобы пропустить): " VERIFY_TON

if [[ "$VERIFY_BTC" != bc1q* ]]; then
    echo "Ожидался SegWit BTC-адрес, начинающийся с bc1q" >&2
    exit 1
fi
if [[ "$VERIFY_EVM" != 0x* ]]; then
    echo "Ожидался EVM-адрес, начинающийся с 0x" >&2
    exit 1
fi

EXTRA_ARGS=()
[ -n "$VERIFY_TRON" ] && EXTRA_ARGS+=(--verify-tron "$VERIFY_TRON")
[ -n "$VERIFY_SOL" ] && EXTRA_ARGS+=(--verify-sol "$VERIFY_SOL")
[ -n "$VERIFY_TON" ] && EXTRA_ARGS+=(--verify-ton "$VERIFY_TON")

"$BIN" derive \
    --config "$CONFIG" \
    --out "$BOOK_DIR/donate-goals.json" \
    --verify-btc "$VERIFY_BTC" \
    --verify-evm "$VERIFY_EVM" \
    ${EXTRA_ARGS[@]+"${EXTRA_ARGS[@]}"}

"$BIN" check \
    --config "$BOOK_DIR/donate-goals.json" \
    --out "$BOOK_DIR/donate-data.json"

echo
echo "Готово! Публичные адреса и начальный прогресс записаны в:"
echo "  $BOOK_DIR/donate-goals.json"
echo "  $BOOK_DIR/donate-data.json"
echo "Проверь их и закоммить в репозиторий книги."

#!/usr/bin/env bash
set -euo pipefail

PREFIX="${HOME}/.local"
STATE_DIR="${XDG_STATE_HOME:-${HOME}/.local/state}/sodashitsu-rust"

while [[ $# -gt 0 ]]; do
  case "$1" in
    --prefix)
      PREFIX="$2"
      shift 2
      ;;
    --state-dir)
      STATE_DIR="$2"
      shift 2
      ;;
    -h|--help)
      cat <<'EOF'
Usage: ./install.sh [--prefix DIR] [--state-dir DIR]

Installs Sodashitsu binaries (soda, sodactl) into <prefix>/bin (default: ~/.local/bin)
and prepares the state directory (default: ~/.local/state/sodashitsu-rust).
EOF
      exit 0
      ;;
    *)
      echo "Unknown option: $1" >&2
      exit 2
      ;;
  esac
done

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
BIN_SRC="${SCRIPT_DIR}/bin"
BIN_DST="${PREFIX}/bin"

if [[ ! -d "${BIN_SRC}" ]]; then
  echo "Error: bin/ directory not found next to install.sh" >&2
  exit 1
fi

mkdir -p "${BIN_DST}"
mkdir -p "${STATE_DIR}"
chmod 700 "${STATE_DIR}"

installed=()
for exe in "${BIN_SRC}"/*; do
  [[ -f "${exe}" ]] || continue
  name="$(basename "${exe}")"
  install -m 755 "${exe}" "${BIN_DST}/${name}"
  installed+=("${name}")
done

echo "Installed: ${installed[*]} -> ${BIN_DST}"
echo "State dir: ${STATE_DIR}"

case ":${PATH}:" in
  *":${BIN_DST}:"*) ;;
  *)
    echo ""
    echo "Note: ${BIN_DST} is not in your PATH. Add this to ~/.bashrc or ~/.zshrc:"
    echo "  export PATH=\"${BIN_DST}:\$PATH\""
    ;;
esac

echo ""
echo "Quick start (local / firewalled PC):"
echo "  ${BIN_DST}/soda serve --state-dir \"${STATE_DIR}\" --listen 127.0.0.1:7780"

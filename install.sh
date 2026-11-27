#!/bin/sh
set -e

# Install cadre from a GitHub release: no Rust toolchain needed.
#
#   curl -fsSL https://raw.githubusercontent.com/angusbezzina/cadre/main/install.sh | sh
#
# Pin a version:       curl -fsSL ... | sh -s -- --version v0.2.0
# Choose the folder:   curl -fsSL ... | INSTALL_DIR=/usr/local/bin sh
#
# With Rust instead:   cargo install --git https://github.com/angusbezzina/cadre

REPO="angusbezzina/cadre"
INSTALL_DIR="${INSTALL_DIR:-$HOME/.local/bin}"
BINARY_NAME="cadre"
REQUESTED_VERSION=""

parse_args() {
    while [ $# -gt 0 ]; do
        case "$1" in
            --version|-v)
                REQUESTED_VERSION="$2"
                shift 2
                ;;
            --version=*)
                REQUESTED_VERSION="${1#--version=}"
                shift
                ;;
            --help|-h)
                echo "Usage: install.sh [--version v0.2.0]"
                echo ""
                echo "Environment variables:"
                echo "  INSTALL_DIR      Where to place the binary (default: ~/.local/bin)"
                exit 0
                ;;
            *)
                echo "Unknown option: $1" >&2
                exit 1
                ;;
        esac
    done
}

# CI sets CADRE_INSTALL_LOCAL_SRC to a built binary, to test this script
# without a tagged release. Not for end users.
main() {
    parse_args "$@"
    detect_platform
    if [ -n "${CADRE_INSTALL_LOCAL_SRC:-}" ]; then
        install_from_local_source
        print_success
        return
    fi
    get_version
    download_and_verify
    install_binary
    print_success
}

install_from_local_source() {
    if [ ! -f "$CADRE_INSTALL_LOCAL_SRC" ]; then
        echo "Error: CADRE_INSTALL_LOCAL_SRC is not a file: $CADRE_INSTALL_LOCAL_SRC" >&2
        exit 1
    fi
    VERSION="local"
    mkdir -p "$INSTALL_DIR"
    cp "$CADRE_INSTALL_LOCAL_SRC" "${INSTALL_DIR}/${BINARY_NAME}"
    chmod +x "${INSTALL_DIR}/${BINARY_NAME}"
    echo "Installed local binary to ${INSTALL_DIR}/${BINARY_NAME}"
}

detect_platform() {
    OS="$(uname -s)"
    ARCH="$(uname -m)"
    case "$OS" in
        Linux)  OS_TARGET="unknown-linux-gnu" ;;
        Darwin) OS_TARGET="apple-darwin" ;;
        *)
            echo "Error: cadre runs on macOS and Linux, not $OS (on Windows, use WSL)" >&2
            exit 1
            ;;
    esac
    case "$ARCH" in
        x86_64)          ARCH_TARGET="x86_64" ;;
        arm64|aarch64)   ARCH_TARGET="aarch64" ;;
        *)
            echo "Error: unsupported architecture: $ARCH" >&2
            exit 1
            ;;
    esac
    TARGET="${ARCH_TARGET}-${OS_TARGET}"
    echo "Platform: $TARGET"
}

get_version() {
    if [ -n "$REQUESTED_VERSION" ]; then
        VERSION="$REQUESTED_VERSION"
    else
        VERSION="$(curl -fsSL "https://api.github.com/repos/${REPO}/releases/latest" \
            | grep '"tag_name"' \
            | sed -E 's/.*"tag_name":[[:space:]]*"([^"]+)".*/\1/')"
        if [ -z "$VERSION" ]; then
            echo "Error: could not find the latest release of ${REPO}" >&2
            exit 1
        fi
    fi
    echo "Version: $VERSION"
}

download_and_verify() {
    BASE="https://github.com/${REPO}/releases/download/${VERSION}"
    TMPDIR="$(mktemp -d)"
    trap 'rm -rf "$TMPDIR"' EXIT

    echo "Downloading ${BINARY_NAME}-${TARGET}..."
    curl -fsSL -o "${TMPDIR}/${BINARY_NAME}" "${BASE}/${BINARY_NAME}-${TARGET}"
    curl -fsSL -o "${TMPDIR}/checksums-sha256.txt" "${BASE}/checksums-sha256.txt"

    EXPECTED="$(grep " ${BINARY_NAME}-${TARGET}\$" "${TMPDIR}/checksums-sha256.txt" | awk '{print $1}')"
    if [ -z "$EXPECTED" ]; then
        echo "Error: no checksum for ${BINARY_NAME}-${TARGET}" >&2
        exit 1
    fi
    if command -v sha256sum >/dev/null 2>&1; then
        ACTUAL="$(sha256sum "${TMPDIR}/${BINARY_NAME}" | awk '{print $1}')"
    elif command -v shasum >/dev/null 2>&1; then
        ACTUAL="$(shasum -a 256 "${TMPDIR}/${BINARY_NAME}" | awk '{print $1}')"
    else
        echo "Error: need sha256sum or shasum to verify the download" >&2
        exit 1
    fi
    if [ "$EXPECTED" != "$ACTUAL" ]; then
        echo "Error: checksum mismatch (expected $EXPECTED, got $ACTUAL)" >&2
        exit 1
    fi
    echo "Checksum verified."
}

install_binary() {
    mkdir -p "$INSTALL_DIR"
    cp "${TMPDIR}/${BINARY_NAME}" "${INSTALL_DIR}/${BINARY_NAME}"
    chmod +x "${INSTALL_DIR}/${BINARY_NAME}"
    echo "Installed to ${INSTALL_DIR}/${BINARY_NAME}"
}

print_success() {
    echo ""
    echo "cadre ${VERSION} installed."
    case ":$PATH:" in
        *":${INSTALL_DIR}:"*) ;;
        *)
            echo ""
            echo "Add ${INSTALL_DIR} to your PATH, in ~/.zshrc or ~/.bashrc:"
            echo "  export PATH=\"${INSTALL_DIR}:\$PATH\""
            ;;
    esac
    echo ""
    echo "Next:"
    echo "  cadre agents          # which agents on this machine cadre can use"
    echo "  cadre init            # write a config with your roster and judge"
    echo "  cadre skill install   # teach your agents (Claude Code, Codex, ...) to use cadre"
}

main "$@"

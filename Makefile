.PHONY: build frontend backend clean install uninstall build-windows icons package-macos package-windows package-all

# User-local install prefix (~/.local/bin is on PATH, so install needs no sudo —
# running make under sudo can leave generated assets root-owned).
PREFIX ?= $(HOME)/.local

# Build everything — frontend first (rust-embed needs the dist at compile time).
build: frontend backend

# Build and type-check the Vue frontend (canonical dist, embedded by the backend).
frontend:
	cd frontend && npm run build

# Build the Rust backend in release mode.
backend:
	cd backend && cargo build --release

# Install the binary to the user-local bin (no sudo needed).
install: build
	@mkdir -p $(PREFIX)/bin
	cp backend/target/release/skerry $(PREFIX)/bin/
# On macOS (esp. 26/Tahoe arm64), the linker's ad-hoc signature is only valid
# in the build path; a cp'd binary has no matching Gatekeeper rule and the kernel
# SIGKILLs it before main() (exit 137). Re-sign explicitly so it runs anywhere.
ifeq ($(shell uname -s),Darwin)
	codesign --force --sign - $(PREFIX)/bin/skerry
endif
	@echo "Installed: $(PREFIX)/bin/skerry"
	@echo "Run 'skerry start' to start the server."

# Remove the installed binary.
uninstall:
	rm -f $(PREFIX)/bin/skerry
	@echo "Uninstalled."

# Cross-compile for Windows x86_64 (requires: rustup target add x86_64-pc-windows-gnu; brew install mingw-w64).
#
# The windows-gnu std ships with a *rustup* toolchain, while `rustc` on PATH may be
# a Homebrew build that has no cross targets — invoking `cargo` alone then fails with
# "can't find crate for `core`". Pick the rustup toolchain that actually owns the
# target and put its bin first so `cargo` resolves the matching `rustc`.
WIN_TOOLCHAIN ?= $(shell for t in $$(rustup toolchain list 2>/dev/null | awk '{print $$1}'); do \
	rustup target list --installed --toolchain $$t 2>/dev/null | grep -qx x86_64-pc-windows-gnu \
		&& { echo $$t; break; }; done)
WIN_ENV = $(if $(WIN_TOOLCHAIN),PATH="$(HOME)/.rustup/toolchains/$(WIN_TOOLCHAIN)/bin:$$PATH",)

build-windows: frontend
	@test -n "$(WIN_TOOLCHAIN)" || echo "warning: no rustup toolchain has x86_64-pc-windows-gnu; run 'rustup target add x86_64-pc-windows-gnu'"
	cd backend && $(WIN_ENV) cargo build --release --target x86_64-pc-windows-gnu
	@echo "Windows binary: backend/target/x86_64-pc-windows-gnu/release/skerry.exe"

# Generate macOS .icns and Windows .ico desktop icons from the canonical 512px asset.
icons:
	chmod +x packaging/generate-icons.sh packaging/macos/build-dmg.sh packaging/windows/build-windows-pkg.sh packaging/linux/build-deb.sh
	./packaging/generate-icons.sh

# Build macOS menu-bar tray app (Skerry.app) and drag-to-Applications DMG into dist/.
package-macos: frontend icons
	cd backend && cargo build --release --features desktop --bin skerry-desktop
	./packaging/macos/build-dmg.sh

# Cross-compile Windows tray app (Skerry.exe) and build portable ZIP + NSIS installer into dist/.
package-windows: frontend icons
	@test -n "$(WIN_TOOLCHAIN)" || echo "warning: no rustup toolchain has x86_64-pc-windows-gnu; run 'rustup target add x86_64-pc-windows-gnu'"
	cd backend && $(WIN_ENV) cargo build --release --features desktop --bin skerry-desktop --target x86_64-pc-windows-gnu
	./packaging/windows/build-windows-pkg.sh

# Build all locally supported desktop packages (macOS DMG + Windows x64 package).
package-all: package-macos package-windows

# Clean build artifacts.
clean:
	rm -rf frontend/dist frontend/dist_new dist
	cd backend && cargo clean

.PHONY: build frontend backend clean install uninstall build-windows

# User-local install prefix (~/.local/bin is on PATH, so install needs no sudo —
# running make under sudo is what used to leave dist_new root-owned).
PREFIX ?= $(HOME)/.local

# Build everything — frontend first (rust-embed needs the dist at compile time).
build: frontend backend

# Build the Vue frontend (output to dist_new, read by rust-embed at compile time).
frontend:
	cd frontend && npx vite build --outDir dist_new --emptyOutDir

# Build the Rust backend in release mode.
backend:
	cd backend && cargo build --release

# Install the binary to the user-local bin (no sudo needed).
install: build
	@mkdir -p $(PREFIX)/bin
	cp backend/target/release/obsidian-brain $(PREFIX)/bin/
# On macOS (esp. 26/Tahoe arm64), the linker's ad-hoc signature is only valid
# in the build path; a cp'd binary has no matching Gatekeeper rule and the kernel
# SIGKILLs it before main() (exit 137). Re-sign explicitly so it runs anywhere.
ifeq ($(shell uname -s),Darwin)
	codesign --force --sign - $(PREFIX)/bin/obsidian-brain
endif
	@echo "Installed: $(PREFIX)/bin/obsidian-brain"
	@echo "Run 'obsidian-brain start' to start the server."

# Remove the installed binary.
uninstall:
	rm -f $(PREFIX)/bin/obsidian-brain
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
	@echo "Windows binary: backend/target/x86_64-pc-windows-gnu/release/obsidian-brain.exe"

# Clean build artifacts.
clean:
	rm -rf frontend/dist frontend/dist_new
	cd backend && cargo clean

# Dev shell for the memview backend (Rust) + Angular frontend. Enter with: nix develop
# Pure-Rust TLS (rustls) so there's no openssl/pkg-config native dep.
{
  description = "memview — web viewer for the Claude memory markdown corpus";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { self, nixpkgs }:
    let
      systems = [ "aarch64-darwin" "x86_64-linux" ];
      forAll = f: nixpkgs.lib.genAttrs systems (s: f nixpkgs.legacyPackages.${s});
    in {
      # The console binary, built the way the machine it runs on is built.
      #
      # ⚠ NOT run from the store. Signing into the store cannot work — a build runs
      # as `nixbld`, which cannot reach the signing key's ACL, and signing a realised
      # path afterwards is undone at the next GC. The installed copy lives at
      # ~/.local/libexec/agent-console, put there by scripts/console-upgrade.sh with
      # an atomic rename, because macOS refuses to write to a running executable.
      #
      # ⚠ Only the Rust half: packaging the Angular build invites esbuild's macOS
      # teardown abort, which lands before index.html is flushed and leaves a
      # directory that exists and is empty. The frontend is published by
      # `publish:console`.
      packages = forAll (pkgs:
      let
        # Shared by both packages below, because the reasoning under it is about
        # the REPOSITORY rather than about either binary.
        workspace = pkgs.lib.fileset.toSource {
          root = ./.;
          fileset = pkgs.lib.fileset.unions [
            ./Cargo.toml
            ./Cargo.lock
            ./bash-oracle
            ./console
            ./reader
            ./tui
            ./src
            # ⚠ One FILE, not the frontend. `console/tests/suite/parse.rs` compares the
            # runner's output against this golden, and without it the read
            # returns "" and the test reports a diff against nothing — which
            # reads as a parser regression rather than a missing fixture.
            ./frontend/projects/console-web/e2e/parsed.fixture.json
          ];
        };
      in {
        console = pkgs.rustPlatform.buildRustPackage {
          pname = "agent-console";
          version = "0.1.0";

          # Named rather than `./.`: the repository root also holds the
          # frontend's node_modules and a 141 MB dist, and a source filter that
          # relies on gitignore would drop a Rust file nobody had staged yet —
          # silently, which is the failure mode worth spending five lines on.
          # `src/` is memview's own, and is here because cargo resolves every
          # workspace member's targets even when asked for one package.
          #
          # ⚠ **Every workspace member belongs here, including ones the console
          # never links.** Cargo loads the manifest of each member named in the
          # root `Cargo.toml` before it builds anything, so an absent directory
          # is not a smaller build — it is `failed to load manifest for
          # workspace member`. Adding `bash-oracle` to the workspace failed this
          # build and nothing else.
          src = workspace;

          cargoLock.lockFile = ./Cargo.lock;
          cargoBuildFlags = [ "--package" "console" ];

          # ⚠ **The tests are NOT run here, and that is not a gap.** The gate's
          # `tests` row runs the same suite on the same source. Running it again
          # here cost 133s against 97s without (2026-10-02, load 2.6), and of
          # this row's five failures since 09-26 four were timeouts and the fifth
          # a test the `tests` row failed in the same run. What this derivation
          # checks is that the published binary builds.
          # dev-lint: allow-docheck-false the gate's `tests` row runs this suite
          doCheck = false;

          meta.mainProgram = "console";
        };

        # The desk-side CLI, and ONLY it: `.#console`'s own `bin/sessions`, so the
        # crate is compiled once per change rather than twice. `test -x` keeps
        # what the gate row is for: a renamed binary fails here, where a bare
        # symlink would point at nothing and pass.
        #
        # ⚠ `bin/sessions` leaves the server OUT: it is installed outside the
        # store by `scripts/console-upgrade.sh`, and shipping it again here would
        # put a second copy on PATH with different upgrade rules.
        sessions = pkgs.runCommand "sessions-0.1.0" { meta.mainProgram = "sessions"; } ''
          test -x ${self.packages.${pkgs.stdenv.hostPlatform.system}.console}/bin/sessions
          mkdir -p $out/bin
          ln -s ${self.packages.${pkgs.stdenv.hostPlatform.system}.console}/bin/sessions $out/bin/sessions
        '';
        # `memory-find`, for every session: it is how a memory without an index
        # line is found (memview#1542), so the word must work in every shell —
        # the argument `sessions` makes above. Built alone: `--bin` keeps the
        # viewer's server and the other memory tools out of this derivation.
        memory-find = pkgs.rustPlatform.buildRustPackage {
          pname = "memory-find";
          version = "0.1.0";
          src = workspace;
          cargoLock.lockFile = ./Cargo.lock;
          cargoBuildFlags = [ "--package" "memview" "--bin" "memory-find" ];
          # dev-lint: allow-docheck-false the gate's `tests` row runs this suite
          doCheck = false;
          meta.mainProgram = "memory-find";
        };
        # The console in a terminal (`tui/`), on PATH as `console`: the word
        # somebody types to open it. The crate's binary is `console-tui`,
        # because the runner's own binary is `console` and two of a name cannot
        # share a target directory; the runner is not on PATH (it is installed
        # as `agent-console` by `scripts/console-upgrade.sh`), so the word is free.
        console-tui = pkgs.rustPlatform.buildRustPackage {
          pname = "console-tui";
          version = "0.1.0";
          src = workspace;
          cargoLock.lockFile = ./Cargo.lock;
          cargoBuildFlags = [ "--package" "console-tui" ];
          # dev-lint: allow-docheck-false the gate's `tests` row runs this suite
          doCheck = false;
          postInstall = "mv $out/bin/console-tui $out/bin/console";
          meta.mainProgram = "console";
        };
        default = self.packages.${pkgs.stdenv.hostPlatform.system}.console;
      });

      devShells = forAll (pkgs: {
        default = pkgs.mkShell {
          # Playwright's browsers come from the lock, not ~/Library/Caches: the
          # driver's version must match @playwright/test's (tables/deps.dhall).
          PLAYWRIGHT_BROWSERS_PATH = pkgs.playwright-driver.browsers;
          PLAYWRIGHT_SKIP_VALIDATE_HOST_REQUIREMENTS = "1";
          packages = [
            pkgs.cargo
            pkgs.rustc
            pkgs.rust-analyzer
            pkgs.rustfmt
            pkgs.clippy
            pkgs.nodejs_24 # Angular 22 frontend (frontend/)
            pkgs.pnpm # the frontend's installer; node ships npm too, ignore it
            # Re-renders gate.dhall into the committed gate.json. The gate can
            # only tell you the table is stale, and names this command when it
            # does — so the command has to be here, or editing the gate means
            # fetching 46 MB from the channel to run the one thing the error
            # message just told you to run.
            pkgs.dhall-json
            # The Python tree's second gate is CPython's own parser, so it has to
            # be a real interpreter; /usr/bin/python3 on a Mac is a stub that asks
            # for Xcode's tools. See bash-oracle's `python-gate`.
            pkgs.python3
          ];
        };
      });
    };
}

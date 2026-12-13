{
  description = "explainer: narrated, timed, animated explainer videos from seek-only HTML scenes";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";

  outputs = { self, nixpkgs }:
    let
      systems = [ "aarch64-darwin" "x86_64-darwin" "x86_64-linux" "aarch64-linux" ];
      forAll = f: nixpkgs.lib.genAttrs systems (system: f system nixpkgs.legacyPackages.${system});

      # Playwright's build of chrome-headless-shell, the same one the probes were measured with.
      # The revision directory is not stable, so the path is a shell glob resolved at build or
      # shell-entry time, never at eval time.
      browserGlob = pkgs:
        "${pkgs.playwright-driver.browsers}/chromium_headless_shell-*/chrome-headless-shell-*/chrome-headless-shell";
    in {
      packages = forAll (system: pkgs: rec {
        explainer = pkgs.rustPlatform.buildRustPackage {
          pname = "explainer";
          version = (builtins.fromTOML (builtins.readFile ./crates/explainer/Cargo.toml)).package.version;
          src = pkgs.lib.cleanSource ./.;
          cargoLock.lockFile = ./Cargo.lock;
          cargoBuildFlags = [ "-p" "explainer" ];
          # Deliberate: the test suite drives a real browser and runs in the devShell (cargo test).
          doCheck = false;
          # nixpkgs defaults aws-lc-sys to a system AWS-LC that is not provided; build it from source.
          preBuild = "unset AWS_LC_SYS_USE_SYSTEM";
          nativeBuildInputs = [ pkgs.makeWrapper ];
          # ffmpeg and ffprobe come from PATH, the browser from EXPLAINER_BROWSER (--set-default so
          # a user override wins). typescript is included, as in the devShell, so `check`
          # type-checks scenes.
          postInstall = ''
            browser=$(echo ${browserGlob pkgs})
            test -x "$browser" || { echo "browser not found: $browser" >&2; exit 1; }
            wrapProgram $out/bin/explainer \
              --prefix PATH : ${pkgs.lib.makeBinPath [ pkgs.ffmpeg-headless pkgs.typescript ]} \
              --set-default EXPLAINER_BROWSER "$browser"
          '';
          meta.mainProgram = "explainer";
        };
        default = explainer;
      });

      # `nix flake check` runs clippy with the belay lint list in clippy.toml. The browser tests
      # stay in the devShell (cargo test).
      checks = forAll (system: pkgs: {
        clippy = self.packages.${system}.explainer.overrideAttrs (old: {
          pname = "explainer-clippy";
          nativeBuildInputs = old.nativeBuildInputs ++ [ pkgs.clippy ];
          buildPhase = "runHook preBuild; cargo clippy --all-targets -- -D warnings; runHook postBuild";
          installPhase = "touch $out";
          postInstall = "";
          dontFixup = true;
        });
      });

      apps = forAll (system: pkgs: {
        default = {
          type = "app";
          program = "${self.packages.${system}.default}/bin/explainer";
        };
      });

      devShells = forAll (system: pkgs: {
        default = pkgs.mkShell {
          packages = with pkgs; [
            rustc cargo clippy rustfmt rust-analyzer
            ffmpeg-headless
            # tsc 7 (the native compiler); `explainer check` runs it when found, to type-check scenes
            typescript
          ];
          shellHook = ''
            export EXPLAINER_BROWSER="$(echo ${browserGlob pkgs})"
          '';
        };
      });
    };
}

{
  description = "explainer: narrated, timed, animated explainer videos from seek-only HTML scenes";

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";

  outputs = { self, nixpkgs }:
    let
      systems = [ "aarch64-darwin" "x86_64-darwin" "x86_64-linux" "aarch64-linux" ];
      forAll = f: nixpkgs.lib.genAttrs systems (s: f nixpkgs.legacyPackages.${s});
    in {
      devShells = forAll (pkgs: {
        default = pkgs.mkShell {
          packages = with pkgs; [
            rustc cargo clippy rustfmt rust-analyzer
            ffmpeg-headless
            # tsc 7 (the native compiler); `explainer check` runs it when found, to type-check scenes
            typescript
          ];
          # The pinned browser the render must use. Playwright's build of chrome-headless-shell,
          # the same one the probes were measured with.
          shellHook = ''
            export EXPLAINER_BROWSER="$(echo ${pkgs.playwright-driver.browsers}/chromium_headless_shell-*/chrome-headless-shell-*/chrome-headless-shell)"
          '';
        };
      });
    };
}

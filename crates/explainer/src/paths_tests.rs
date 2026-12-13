//! The config file and the browser cache come from belay's resolvers with this tool's
//! `EXPLAINER` prefix. These tests pin each step of the lookup order through `Env`, so the
//! process environment is never touched.

use std::path::{Path, PathBuf};

use belay_core::{Env, PathError, cache_dir, config_path};

use crate::TOOL;

fn env(vars: &[(&str, &str)]) -> Env {
    Env {
        vars: vars
            .iter()
            .map(|(k, v)| ((*k).into(), (*v).into()))
            .collect(),
        ..Env::default()
    }
}

fn config(vars: &[(&str, &str)]) -> Result<PathBuf, PathError> {
    config_path(&TOOL, None, &env(vars))
}

fn cache(vars: &[(&str, &str)]) -> Result<PathBuf, PathError> {
    cache_dir(&TOOL, &env(vars))
}

#[test]
fn config_variable_wins_over_xdg_and_home() {
    let got = config(&[
        ("EXPLAINER_CONFIG", "/x/c.toml"),
        ("XDG_CONFIG_HOME", "/xdg"),
        ("HOME", "/home/u"),
    ]);
    assert_eq!(got.unwrap(), Path::new("/x/c.toml"));
}

#[test]
fn config_uses_an_absolute_xdg_config_home() {
    let got = config(&[("XDG_CONFIG_HOME", "/xdg"), ("HOME", "/home/u")]);
    assert_eq!(got.unwrap(), Path::new("/xdg/explainer/config.toml"));
}

#[test]
fn config_ignores_a_relative_xdg_config_home_and_falls_to_home() {
    let got = config(&[("XDG_CONFIG_HOME", "rel/xdg"), ("HOME", "/home/u")]);
    assert_eq!(
        got.unwrap(),
        Path::new("/home/u/.config/explainer/config.toml")
    );
}

#[test]
fn config_uses_home_alone() {
    let got = config(&[("HOME", "/home/u")]);
    assert_eq!(
        got.unwrap(),
        Path::new("/home/u/.config/explainer/config.toml")
    );
}

#[test]
fn config_fails_when_nothing_locates_it() {
    assert!(config(&[]).is_err());
    assert!(
        config(&[("HOME", "relative")]).is_err(),
        "a relative HOME is ignored"
    );
    assert!(config(&[("EXPLAINER_CONFIG", ""), ("HOME", "")]).is_err());
}

#[test]
fn cache_variable_wins_over_xdg_and_home() {
    let got = cache(&[
        ("EXPLAINER_CACHE", "/c"),
        ("XDG_CACHE_HOME", "/xdg"),
        ("HOME", "/home/u"),
    ]);
    assert_eq!(got.unwrap(), Path::new("/c"));
}

#[test]
fn cache_uses_an_absolute_xdg_cache_home() {
    let got = cache(&[("XDG_CACHE_HOME", "/xdg"), ("HOME", "/home/u")]);
    assert_eq!(got.unwrap(), Path::new("/xdg/explainer"));
}

#[test]
fn cache_ignores_a_relative_xdg_cache_home_and_falls_to_home() {
    let got = cache(&[("XDG_CACHE_HOME", "rel"), ("HOME", "/home/u")]);
    assert_eq!(got.unwrap(), Path::new("/home/u/.cache/explainer"));
}

#[test]
fn cache_fails_when_nothing_locates_it() {
    assert!(cache(&[]).is_err());
}

#[test]
fn the_browser_installs_below_the_cache_directory() {
    let cache = cache(&[("HOME", "/home/u")]).unwrap();
    let dir = crate::install::install_dir(&cache);
    assert_eq!(
        dir,
        Path::new("/home/u/.cache/explainer/browser").join(crate::install::BROWSER_VERSION)
    );
}

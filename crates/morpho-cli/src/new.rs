//! `morpho new NAME`: an app laid out as docs/project-structure.md says,
//! taking `morpho-ui` from crates.io. It builds as it is: `cargo run` opens
//! the desktop preview, `morpho android run` and `morpho ios run` put it on
//! a phone.

use std::fs;
use std::path::{Path, PathBuf};

use crate::bail;
use crate::util::{parse_flags, Result};

/// The files of a new app, `{name}` and `{morpho}` filled in.
const FILES: &[(&str, &str)] = &[
    ("Cargo.toml", include_str!("../templates/new/Cargo.toml.in")),
    (".gitignore", include_str!("../templates/new/gitignore")),
    ("README.md", include_str!("../templates/new/README.md")),
    ("src/lib.rs", include_str!("../templates/new/src/lib.rs")),
    ("src/main.rs", include_str!("../templates/new/src/main.rs")),
    (
        "src/routes.rs",
        include_str!("../templates/new/src/routes.rs"),
    ),
    (
        "src/theme.rs",
        include_str!("../templates/new/src/theme.rs"),
    ),
    (
        "src/pages/mod.rs",
        include_str!("../templates/new/src/pages/mod.rs"),
    ),
    (
        "src/pages/home.rs",
        include_str!("../templates/new/src/pages/home.rs"),
    ),
    (
        "src/pages/details.rs",
        include_str!("../templates/new/src/pages/details.rs"),
    ),
    (
        "src/components/mod.rs",
        include_str!("../templates/new/src/components/mod.rs"),
    ),
    (
        "src/components/card.rs",
        include_str!("../templates/new/src/components/card.rs"),
    ),
    (
        "assets/README.md",
        include_str!("../templates/new/assets/README.md"),
    ),
];

pub fn run(args: &[&str]) -> Result {
    let Some((&name, rest)) = args.split_first() else {
        bail!("`new` needs the app's name: morpho new my_app");
    };
    check_name(name)?;
    let mut dir = PathBuf::from(name);
    // `--morpho-path DIR` takes the Morpho crates from a clone of the
    // repository instead of crates.io (Morpho's own CI checks new apps so).
    let mut morpho = format!("\"{}\"", env!("CARGO_PKG_VERSION"));
    for (flag, value) in parse_flags(rest, &["--path", "--morpho-path"])? {
        match flag {
            "--path" => dir = PathBuf::from(value),
            _ => {
                let ui = Path::new(value).join("crates").join("morpho-ui");
                let ui = fs::canonicalize(&ui)
                    .map_err(|e| format!("no Morpho repository at {value}: {e}"))?;
                morpho = format!("{{ path = {:?} }}", ui.display().to_string());
            }
        }
    }
    if dir.exists() && fs::read_dir(&dir)?.next().is_some() {
        bail!("{} already exists and is not empty", dir.display());
    }
    for (path, template) in FILES {
        let file = dir.join(path);
        fs::create_dir_all(file.parent().expect("files are in a folder"))?;
        fs::write(&file, fill(template, name, &morpho))?;
    }
    println!(
        "Created {name} in {}.\n\n  cd {}\n  cargo run                 the desktop preview\n  morpho android run        a phone or an emulator\n  morpho ios run            the iOS simulator (macOS)\n\n`morpho doctor` checks the tools each platform needs.",
        dir.display(),
        dir.display()
    );
    Ok(())
}

/// A Cargo package name that is also a Rust identifier once `-` becomes
/// `_`, and that Android and iOS accept in an app ID.
fn check_name(name: &str) -> Result {
    let ok = name.chars().next().is_some_and(|c| c.is_ascii_lowercase())
        && name
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-');
    if !ok {
        bail!(
            "`{name}` cannot name an app: use lowercase letters, digits, `_` and `-`, \
             starting with a letter (my_app)"
        );
    }
    Ok(())
}

fn fill(template: &str, name: &str, morpho: &str) -> String {
    template
        .replace("{name}", name)
        .replace("{crate}", &name.replace('-', "_"))
        .replace("{title}", &title(name))
        .replace("{morpho}", morpho)
}

/// `my_app` → `My app`, for the home screen's title.
fn title(name: &str) -> String {
    let words = name.replace(['_', '-'], " ");
    let mut chars = words.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_must_suit_cargo_android_and_ios() {
        assert!(check_name("my_app").is_ok());
        assert!(check_name("shop-2").is_ok());
        for bad in ["", "MyApp", "2fast", "my app", "café", "_x"] {
            assert!(check_name(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn templates_are_filled() {
        let lib = fill(FILES[3].1, "my-shop", "\"0.1.0\"");
        assert!(lib.contains("morpho_ui::main!(my_shop())"));
        assert!(!lib.contains("{name}") && !lib.contains("{crate}"));
        let manifest = fill(FILES[0].1, "my-shop", "\"0.1.0\"");
        assert!(manifest.contains("name = \"my-shop\""));
        assert!(manifest.contains("morpho-ui = \"0.1.0\""));
        assert_eq!(title("my_shop"), "My shop");
    }

    #[test]
    fn it_writes_an_app_and_refuses_a_full_folder() {
        let dir = std::env::temp_dir().join(format!("morpho-new-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        let path = dir.to_string_lossy().into_owned();
        run(&["demo", "--path", &path]).unwrap();
        for (file, _) in FILES {
            assert!(dir.join(file).is_file(), "{file}");
        }
        assert!(run(&["demo", "--path", &path]).is_err());
        fs::remove_dir_all(&dir).unwrap();
    }
}

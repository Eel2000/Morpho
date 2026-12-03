//! The Gradle path: an app's `examples/<app>/android` project, which includes the
//! Kotlin host from the morpho-android crate and runs cargo-ndk itself.

use std::fs;
use std::path::PathBuf;

use super::{with_jdk, Sdk};
use crate::bail;
use crate::util::{cmd, exec, root, Result};

pub struct GradleProject {
    dir: PathBuf,
}

impl GradleProject {
    pub fn find(app: &str) -> Option<Self> {
        let dir = root().join("examples").join(app).join("android");
        dir.join("settings.gradle.kts")
            .is_file()
            .then_some(GradleProject { dir })
    }

    fn app_script(&self) -> PathBuf {
        self.dir.join("app").join("build.gradle.kts")
    }

    /// Why `build` / `run` must use Gradle instead of the fast path, if they must.
    ///
    /// The rule: the app module declares a dependency other than the Morpho host
    /// (`implementation(project(":morpho"))`), or has its own Java/Kotlin sources,
    /// resources or assets under `app/src/main`. The fast path packages only the
    /// host and the Rust library, so anything else needs Gradle.
    pub fn reason(&self) -> Option<String> {
        for extra in ["java", "kotlin", "res", "assets"] {
            if self.dir.join("app/src/main").join(extra).is_dir() {
                return Some(format!("the app has app/src/main/{extra}"));
            }
        }
        let script = fs::read_to_string(self.app_script()).ok()?;
        let extra = dependency_lines(&script).find(|line| !line.contains("project(\":morpho\")"));
        extra.map(|line| format!("app/build.gradle.kts declares `{line}`"))
    }

    /// The `applicationId` from `app/build.gradle.kts`.
    pub fn application_id(&self) -> Result<String> {
        let script = self.app_script();
        let text = fs::read_to_string(&script)?;
        text.lines()
            .filter_map(|line| line.trim().strip_prefix("applicationId"))
            .filter_map(|rest| rest.split('"').nth(1))
            .next()
            .map(str::to_string)
            .ok_or_else(|| format!("no `applicationId = \"...\"` in {}", script.display()).into())
    }

    /// The `android:label` of the app's manifest, if it is a plain string.
    pub fn label(&self) -> Option<String> {
        let manifest =
            fs::read_to_string(self.dir.join("app/src/main/AndroidManifest.xml")).ok()?;
        let label = manifest
            .split("android:label=\"")
            .nth(1)?
            .split('"')
            .next()?;
        (!label.starts_with('@')).then(|| label.to_string())
    }

    /// `gradlew assembleDebug` for `abis`; returns the APK.
    pub fn assemble_debug(&self, sdk: &Sdk, abis: &[String]) -> Result<PathBuf> {
        self.gradlew(sdk, "assembleDebug", abis)?;
        self.output("app/build/outputs/apk/debug/app-debug.apk")
    }

    /// `gradlew bundleRelease`; returns the AAB. With no ABIs given, the
    /// project's defaults apply.
    pub fn bundle_release(&self, sdk: &Sdk, abis: &[String]) -> Result<PathBuf> {
        self.gradlew(sdk, "bundleRelease", abis)?;
        self.output("app/build/outputs/bundle/release/app-release.aab")
    }

    fn gradlew(&self, sdk: &Sdk, task: &str, abis: &[String]) -> Result {
        let gradlew = self.dir.join(if cfg!(windows) {
            "gradlew.bat"
        } else {
            "gradlew"
        });
        let mut gradle = cmd(&gradlew);
        gradle
            .current_dir(&self.dir)
            .arg(task)
            .env("ANDROID_HOME", &sdk.home);
        if !abis.is_empty() {
            gradle.arg(format!("-Pmorpho.abis={}", abis.join(",")));
        }
        exec(with_jdk(&mut gradle)?)
    }

    fn output(&self, rel: &str) -> Result<PathBuf> {
        let path = self.dir.join(rel);
        if !path.is_file() {
            bail!("Gradle finished but {} is missing", path.display());
        }
        Ok(path)
    }
}

/// The non-empty, non-comment lines inside `dependencies { ... }`.
fn dependency_lines(script: &str) -> impl Iterator<Item = &str> {
    let mut inside = false;
    script.lines().map(str::trim).filter(move |line| {
        if !inside {
            inside = line.starts_with("dependencies") && line.ends_with('{');
            return false;
        }
        if *line == "}" {
            inside = false;
            return false;
        }
        !line.is_empty() && !line.starts_with("//")
    })
}

#[cfg(test)]
mod tests {
    use super::dependency_lines;

    #[test]
    fn finds_dependencies_beyond_the_host() {
        let script = "android {\n}\n\ndependencies {\n    // the host\n    implementation(project(\":morpho\"))\n    implementation(\"androidx.core:core:1.0\")\n}\n";
        let lines: Vec<_> = dependency_lines(script).collect();
        assert_eq!(
            lines,
            [
                "implementation(project(\":morpho\"))",
                "implementation(\"androidx.core:core:1.0\")"
            ]
        );
    }
}

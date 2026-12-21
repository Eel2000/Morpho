//! Which files a picker lets the user choose.

use std::fmt;

/// The files a picker offers: by MIME type, by extension, or both (a file
/// that matches either is offered). An empty filter offers every file.
///
/// ```
/// use morpho_files::FileFilter;
///
/// let notes = FileFilter::new()
///     .types(["image/*", "application/pdf"])
///     .extensions(["md", "txt"]);
/// assert_eq!(notes.to_string(), "image/*, application/pdf, .md, .txt");
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileFilter {
    types: Vec<String>,
    extensions: Vec<String>,
}

impl FileFilter {
    /// Every file.
    pub fn new() -> Self {
        Self::default()
    }

    /// Images.
    pub fn images() -> Self {
        Self::new().types(["image/*"])
    }

    /// Videos.
    pub fn videos() -> Self {
        Self::new().types(["video/*"])
    }

    /// Music and recordings.
    pub fn audio() -> Self {
        Self::new().types(["audio/*"])
    }

    /// PDF documents.
    pub fn pdf() -> Self {
        Self::new().types(["application/pdf"])
    }

    /// Text files: plain text, CSV, HTML, Markdown, source code.
    pub fn text() -> Self {
        Self::new().types(["text/*"])
    }

    /// Also offers files of these MIME types: `application/pdf`, or
    /// `image/*` for every image.
    pub fn types<T: Into<String>>(mut self, types: impl IntoIterator<Item = T>) -> Self {
        for t in types {
            add(&mut self.types, t.into().trim().to_ascii_lowercase());
        }
        self
    }

    /// Also offers files with these extensions, with or without the dot:
    /// `md`, `.csv`. For the formats a MIME type does not name.
    pub fn extensions<T: Into<String>>(mut self, extensions: impl IntoIterator<Item = T>) -> Self {
        for e in extensions {
            let e = e.into();
            add(
                &mut self.extensions,
                e.trim().trim_start_matches('.').to_lowercase(),
            );
        }
        self
    }

    /// The MIME types it asks for.
    #[cfg_attr(not(any(target_os = "android", target_os = "ios")), allow(dead_code))]
    pub(crate) fn mime_types(&self) -> &[String] {
        &self.types
    }

    /// The extensions it asks for, lower case and without the dot.
    pub(crate) fn wanted_extensions(&self) -> &[String] {
        &self.extensions
    }

    /// Whether it lets a file through. `type_extension` is the extension
    /// that goes with the file's MIME type, for a file whose name has none
    /// (cloud providers often leave it out).
    pub(crate) fn accepts(
        &self,
        name: &str,
        mime_type: Option<&str>,
        type_extension: Option<&str>,
    ) -> bool {
        if self.types.is_empty() && self.extensions.is_empty() {
            return true;
        }
        if self.types.iter().any(|t| type_matches(t, mime_type)) {
            return true;
        }
        let extension = extension(name).or(type_extension.map(str::to_lowercase));
        extension.is_some_and(|e| self.extensions.iter().any(|x| same_extension(x, &e)))
    }
}

/// `image/*, .md`: for messages.
impl fmt::Display for FileFilter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.types.is_empty() && self.extensions.is_empty() {
            return f.write_str("any file");
        }
        let types = self.types.iter().cloned();
        let extensions = self.extensions.iter().map(|e| format!(".{e}"));
        let all: Vec<String> = types.chain(extensions).collect();
        f.write_str(&all.join(", "))
    }
}

fn add(list: &mut Vec<String>, item: String) {
    if !item.is_empty() && !list.contains(&item) {
        list.push(item);
    }
}

/// The name's extension in lower case. `.profile` has none, nor does
/// `Notes v1. Draft`: an extension is letters and digits.
pub(crate) fn extension(name: &str) -> Option<String> {
    let (stem, extension) = name.rsplit_once('.')?;
    let is_one = !stem.is_empty()
        && !extension.is_empty()
        && extension.chars().all(|c| c.is_alphanumeric() || c == '_');
    is_one.then(|| extension.to_lowercase())
}

/// Whether MIME type `actual` is `wanted`, which may be `image/*` or `*/*`.
fn type_matches(wanted: &str, actual: Option<&str>) -> bool {
    if wanted == "*/*" {
        return true;
    }
    let Some(actual) = actual else { return false };
    // `text/plain; charset=utf-8` is `text/plain`.
    let actual = actual.split(';').next().unwrap_or_default().trim();
    match wanted.strip_suffix('*') {
        Some(family) => {
            family.ends_with('/')
                && actual
                    .get(..family.len())
                    .is_some_and(|a| a.eq_ignore_ascii_case(family))
        }
        None => actual.eq_ignore_ascii_case(wanted),
    }
}

/// Two spellings of the same format count as one: an app that asks for
/// `jpg` also gets `photo.jpeg`, as iOS's picker does.
fn same_extension(a: &str, b: &str) -> bool {
    const SAME: [[&str; 2]; 6] = [
        ["jpg", "jpeg"],
        ["htm", "html"],
        ["tif", "tiff"],
        ["mpg", "mpeg"],
        ["yml", "yaml"],
        ["mid", "midi"],
    ];
    a == b || SAME.iter().any(|s| s.contains(&a) && s.contains(&b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_filter_accepts_every_file() {
        assert!(FileFilter::new().accepts("notes", None, None));
        assert_eq!(FileFilter::new().to_string(), "any file");
    }

    #[test]
    fn a_mime_type_matches_itself_or_its_family() {
        let f = FileFilter::images().types(["application/pdf"]);
        assert!(f.accepts("a", Some("image/heic"), None));
        assert!(f.accepts("a", Some("Application/PDF; x=1"), None));
        assert!(!f.accepts("a.png", Some("text/plain"), None));
        assert!(!f.accepts("a.png", None, None));
        assert!(!f.accepts("a", Some("imagery/png"), None));
        assert!(FileFilter::new().types(["*/*"]).accepts("a", None, None));
    }

    #[test]
    fn an_extension_matches_whatever_its_case_or_dot() {
        let f = FileFilter::new().extensions([".MD", "txt", "txt", ""]);
        assert_eq!(f.to_string(), ".md, .txt");
        assert!(f.accepts("Read me.md", Some("application/octet-stream"), None));
        assert!(f.accepts("LOG.TXT", None, None));
        assert!(!f.accepts("app.log", Some("text/plain"), Some("txt")));
        assert!(!f.accepts("md", None, None));
    }

    #[test]
    fn a_name_without_an_extension_goes_by_its_type() {
        let f = FileFilter::new().extensions(["pdf"]);
        assert!(f.accepts("Report", Some("application/pdf"), Some("pdf")));
        assert!(!f.accepts("Report", Some("text/plain"), Some("txt")));
    }

    #[test]
    fn two_spellings_of_an_extension_are_one_format() {
        let f = FileFilter::new().extensions(["jpg", "yaml"]);
        assert!(f.accepts("a.jpeg", None, None));
        assert!(f.accepts("a.yml", None, None));
        assert!(!f.accepts("a.html", None, None));
    }

    #[test]
    fn an_extension_is_letters_and_digits_after_a_stem() {
        assert_eq!(extension("a.tar.GZ").as_deref(), Some("gz"));
        assert_eq!(extension(".profile"), None);
        assert_eq!(extension("Notes v1. Draft"), None);
        assert_eq!(extension("end."), None);
    }
}

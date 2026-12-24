//! Windows paths as text: either slash, any case. Nothing here touches the disk.

/// The components of a path: `C:\a/b\` is `["C:", "a", "b"]`.
pub fn parts(path: &str) -> Vec<&str> {
    path.split(['\\', '/'])
        .filter(|part| !part.is_empty())
        .collect()
}

/// The four Turkish i's count as one letter: hiding a little too much beats missing a folder.
pub fn same(a: &str, b: &str) -> bool {
    let fold = |text: &str| text.replace(['İ', 'ı'], "i").to_lowercase();
    fold(a) == fold(b)
}

/// Whether both name the same folder.
pub fn same_folder(a: &str, b: &str) -> bool {
    below(a, b).is_some_and(|rest| rest.is_empty())
}

/// What is left of `path` below `base`; `None` when it lies elsewhere.
pub fn below<'a>(base: &str, path: &'a str) -> Option<Vec<&'a str>> {
    let base = parts(base);
    let path = parts(path);
    let inside = !base.is_empty()
        && path.len() >= base.len()
        && base.iter().zip(&path).all(|(a, b)| same(a, b));
    // `..` could lead out again.
    (inside && !path.contains(&"..")).then(|| path.into_iter().skip(base.len()).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn below_ignores_case_and_slashes() {
        assert_eq!(
            below(r"E:\Work\App", "e:/work/app/src/main.rs"),
            Some(vec!["src", "main.rs"])
        );
        assert_eq!(below(r"E:\Work\App\", r"E:\Work\App"), Some(vec![]));
        assert_eq!(below(r"E:\Work\App", r"E:\Work\Apples\x"), None);
        assert_eq!(below(r"E:\Work\App", r"E:\Work\App\..\Secret\x"), None);
        assert_eq!(below("", r"E:\x"), None);
        assert!(same("MÜŞTERİ", "müşteri") && same("SIR", "sır"));
    }
}

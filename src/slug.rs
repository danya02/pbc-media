pub fn slugify(name: &str) -> String {
    let lower = name.to_lowercase();
    let mut slug = String::with_capacity(lower.len());
    let mut prev_was_sep = true; // treat start as separator to avoid leading hyphen
    for ch in lower.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch);
            prev_was_sep = false;
        } else if !prev_was_sep {
            slug.push('-');
            prev_was_sep = true;
        }
    }
    // trim trailing hyphen left by the loop
    if slug.ends_with('-') {
        slug.pop();
    }
    slug
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spaces_become_hyphens() {
        assert_eq!(slugify("hello world"), "hello-world");
    }

    #[test]
    fn uppercase_lowercased() {
        assert_eq!(slugify("My Drive"), "my-drive");
    }

    #[test]
    fn multiple_spaces_collapse() {
        assert_eq!(slugify("a  b   c"), "a-b-c");
    }

    #[test]
    fn special_chars_stripped() {
        assert_eq!(slugify("digital keyboard (2023)!"), "digital-keyboard-2023");
    }

    #[test]
    fn leading_trailing_non_alnum_trimmed() {
        assert_eq!(slugify("  --my drive--  "), "my-drive");
    }

    #[test]
    fn already_clean() {
        assert_eq!(slugify("portable-drives"), "portable-drives");
    }

    #[test]
    fn empty_string() {
        assert_eq!(slugify(""), "");
    }

    #[test]
    fn only_special_chars() {
        assert_eq!(slugify("!!! ###"), "");
    }

    #[test]
    fn long_real_world_name() {
        assert_eq!(
            slugify("digital keyboard performance recordings flash drive"),
            "digital-keyboard-performance-recordings-flash-drive"
        );
    }
}

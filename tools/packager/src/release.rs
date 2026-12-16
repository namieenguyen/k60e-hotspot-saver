use std::collections::HashMap;

use crate::Result;

pub fn properties(text: &str) -> Result<HashMap<&str, &str>> {
    text.lines()
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .map(|line| {
            line.split_once('=')
                .ok_or_else(|| format!("Invalid property: {line}").into())
        })
        .collect()
}

#[derive(Clone, Copy)]
pub struct Version<'a> {
    pub tag: &'a str,
    pub code: u64,
    components: [u64; 3],
}

impl<'a> Version<'a> {
    pub fn parse(props: &HashMap<&str, &'a str>) -> Result<Self> {
        let tag = *props.get("version").ok_or("Missing version")?;
        let invalid_version = "Use vMAJOR.MINOR.PATCH for version";
        let mut parts = tag.strip_prefix('v').ok_or(invalid_version)?.split('.');
        let mut components = [0; 3];
        for number in &mut components {
            *number = decimal(parts.next().ok_or(invalid_version)?).ok_or(invalid_version)?;
        }
        if parts.next().is_some() {
            return Err(invalid_version.into());
        }
        let code = props
            .get("versionCode")
            .and_then(|code| decimal(code))
            .ok_or("Invalid versionCode")?;
        Ok(Self {
            tag,
            components,
            code,
        })
    }
}

fn decimal(value: &str) -> Option<u64> {
    if value.bytes().all(|byte| byte.is_ascii_digit()) {
        value.parse().ok()
    } else {
        None
    }
}

pub fn tag<'a>(
    current: Version<'a>,
    git_ref: &str,
    previous: Option<Version<'_>>,
) -> Result<Option<&'a str>> {
    if let Some(tag) = git_ref.strip_prefix("refs/tags/") {
        if tag != current.tag {
            return Err(format!("Tag must match module version {}", current.tag).into());
        }
        return Ok(Some(current.tag));
    }
    let Some(previous) =
        previous.filter(|old| git_ref == "refs/heads/main" && current.components > old.components)
    else {
        return Ok(None);
    };
    if current.code <= previous.code {
        return Err("Increase versionCode for a new release".into());
    }
    Ok(Some(current.tag))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAIN: &str = "refs/heads/main";

    fn version(value: &str) -> Version<'_> {
        Version::parse(&properties(value).unwrap()).unwrap()
    }

    #[test]
    fn releases_only_version_increases_on_main() {
        let previous = version("version=v1.0.0\nversionCode=10000\n");
        let current = version("version=v1.1.0\nversionCode=10100\n");
        let next = version("version=v1.10.0\nversionCode=11000\n");

        assert_eq!(tag(current, MAIN, Some(previous)).unwrap(), Some("v1.1.0"));
        assert_eq!(tag(current, MAIN, Some(current)).unwrap(), None);
        assert_eq!(tag(previous, MAIN, Some(current)).unwrap(), None);
        assert_eq!(
            tag(current, "refs/heads/dev", Some(previous)).unwrap(),
            None
        );
        assert_eq!(tag(current, MAIN, None).unwrap(), None);
        assert_eq!(tag(next, MAIN, Some(current)).unwrap(), Some("v1.10.0"));

        let stale_code = version("version=v1.1.0\nversionCode=10000\n");
        assert!(
            tag(stale_code, MAIN, Some(previous))
                .unwrap_err()
                .to_string()
                .contains("versionCode")
        );
    }

    #[test]
    fn requires_a_matching_release_tag() {
        let current = version("version=v1.1.0\nversionCode=10100\n");
        assert_eq!(
            tag(current, "refs/tags/v1.1.0", None).unwrap(),
            Some("v1.1.0")
        );
        assert!(
            tag(current, "refs/tags/v1.0.0", None)
                .unwrap_err()
                .to_string()
                .contains("Tag must match")
        );
    }
}

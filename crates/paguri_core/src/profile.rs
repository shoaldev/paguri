//! Named profiles: the name that `AWS_PROFILE` uses.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::{Error, Result};

const DEFAULT: &str = "default";

/// Letters, digits and `. _ - / @ + :`. Upper and lower case differ, as they do for AWS tools.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct ProfileName(String);

impl ProfileName {
    pub fn new(name: impl Into<String>) -> Result<Self> {
        let name = name.into();
        if name.is_empty() {
            return Err(Error::WrongInput("A profile needs a name"));
        }
        let allowed = |c: char| c.is_ascii_alphanumeric() || "._-/@+:".contains(c);
        if !name.chars().all(allowed) {
            return Err(Error::WrongInput(
                "A profile name can have letters, digits and . _ - / @ + :",
            ));
        }
        Ok(Self(name))
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }

    pub fn is_default(&self) -> bool {
        self.0 == DEFAULT
    }
}

impl Default for ProfileName {
    fn default() -> Self {
        Self(DEFAULT.into())
    }
}

impl fmt::Display for ProfileName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for ProfileName {
    type Error = Error;

    fn try_from(name: String) -> Result<Self> {
        Self::new(name)
    }
}

impl From<ProfileName> for String {
    fn from(name: ProfileName) -> Self {
        name.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_letters_digits_and_the_signs_aws_accepts() {
        for name in ["default", "Shop-Prod_1", "a.b/c@d+e:f"] {
            assert_eq!(ProfileName::new(name).unwrap().as_str(), name);
        }
    }

    #[test]
    fn refuses_everything_else() {
        for name in ["", " ", "a b", "a]", "a\nb", "é", "a#", "a=b", "\"a\""] {
            assert!(ProfileName::new(name).is_err(), "{name:?}");
        }
    }

    #[test]
    fn upper_and_lower_case_differ() {
        assert_ne!(ProfileName::new("Shop"), ProfileName::new("shop"));
        assert!(!ProfileName::new("Default").unwrap().is_default());
    }
}

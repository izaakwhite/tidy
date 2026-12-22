use crate::checks::Category;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CheckName {
    pub category: Category,
    pub sub: Option<&'static str>,
}

impl CheckName {
    pub fn parse(name: &str) -> Option<Self> {
        let (slug, sub) = match name.split_once('/') {
            Some((slug, sub)) => (slug, Some(sub)),
            None => (name, None),
        };
        let category = Category::ALL.into_iter().find(|c| c.slug() == slug)?;
        let sub = match sub {
            Some(sub) => Some(*category.subs().iter().find(|s| **s == sub)?),
            None => None,
        };
        Some(CheckName { category, sub })
    }

    pub fn covers(&self, category: Category, sub: &str) -> bool {
        self.category == category && self.sub.is_none_or(|s| s == sub)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_categories_and_subs() {
        let all = CheckName::parse("move").unwrap();
        assert!(all.covers(Category::Move, "inline") && all.covers(Category::Move, "important"));
        let one = CheckName::parse("duplicate/partial").unwrap();
        assert!(one.covers(Category::Duplicate, "partial") && !one.covers(Category::Duplicate, "props"));
        for bad in ["", "dup", "move/", "move/exact", "duplicate/partial/x", "Move"] {
            assert!(CheckName::parse(bad).is_none(), "{bad}");
        }
    }
}

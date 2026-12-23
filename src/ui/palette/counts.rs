//! One catalog pass per search/filter change. Selection and hover only read totals.
use super::{BrowserTag, Palette, PaletteCategory, tags};

#[derive(Default)]
pub(super) struct Counts {
    categories: [usize; Palette::CATEGORIES.len()],
    tags: [usize; BrowserTag::ALL.len()],
    matches: usize,
}

impl Palette {
    fn counts(&self) -> &Counts {
        self.counts.get_or_init(|| {
            let mut totals = Counts::default();
            for entry in self.all_entries() {
                let favorite = self.favorites.contains(&entry.id);
                let recent = self.recents.contains(&entry.id);
                let tags = entry.tags();
                if self.active_tags.iter().all(|t| tags.contains(t)) {
                    for category in Self::CATEGORIES {
                        if category.matches(&entry, favorite, recent) {
                            totals.categories[category as usize] += 1;
                        }
                    }
                }
                if !self.query.is_empty() && tags::entry_match_score(&entry, &self.query).is_none()
                {
                    continue;
                }
                totals.matches += 1;
                if self.category.matches(&entry, favorite, recent) {
                    for tag in BrowserTag::ALL {
                        if tags.contains(&tag) {
                            totals.tags[tag as usize] += 1;
                        }
                    }
                }
            }
            totals
        })
    }

    pub fn category_count(&self, cat: PaletteCategory) -> usize {
        self.counts().categories[cat as usize]
    }

    pub fn tag_count(&self, tag: BrowserTag) -> usize {
        self.counts().tags[tag as usize]
    }

    pub fn all_match_count(&self) -> usize {
        self.counts().matches
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn browser_counts_follow_search_tags_favorites_and_recents() {
        let mut palette = Palette::new();
        let item = palette.results()[0].id.clone();
        assert_eq!(palette.category_count(PaletteCategory::Favorites), 0);
        palette.toggle_favorite(&item);
        assert_eq!(palette.category_count(PaletteCategory::Favorites), 1);
        palette.record_recent(&item);
        assert_eq!(palette.category_count(PaletteCategory::Recent), 1);
        let native = palette.tag_count(BrowserTag::Native);
        assert!(native > 0);
        palette.toggle_tag(BrowserTag::Native);
        assert_eq!(palette.category_count(PaletteCategory::All), native);
        palette.set_query("zz-dead-search-zz");
        assert_eq!(palette.all_match_count(), 0);
        assert_eq!(palette.tag_count(BrowserTag::Native), 0);
        palette.clear_filters();
        assert_eq!(palette.tag_count(BrowserTag::Native), native);
    }
}

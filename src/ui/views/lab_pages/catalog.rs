//! The bank keeps original program IDs. Filtering only changes the list of indices.
use super::{BANK, lab};
use std::{
    collections::{BTreeMap, BTreeSet},
    fs, io,
    path::{Path, PathBuf},
    sync::LazyLock,
};

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub(super) enum Filter {
    #[default]
    All,
    Stars,
    Recent,
    Factory,
    Family(&'static str),
}

pub(super) struct Item {
    pub name: &'static str,
    pub group: &'static str,
    pub factory: Option<usize>,
    pub key: String,
    search: String,
}

impl Item {
    fn new(name: &'static str, group: &'static str, factory: Option<usize>) -> Self {
        let source = if factory.is_some() {
            "factory"
        } else {
            "local"
        };
        Self {
            name,
            group,
            factory,
            key: format!("{source}\t{group}\t{name}"),
            search: format!("{name} {group}").to_lowercase(),
        }
    }
    pub fn title(&self) -> &'static str {
        self.name.trim_start_matches("Lab 440 · ")
    }
}

pub(super) struct Catalog {
    pub items: Vec<Item>,
    pub families: BTreeMap<&'static str, usize>,
    pub keys: BTreeSet<String>,
    pub names: BTreeMap<&'static str, usize>,
}
pub(super) static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    let mut families = BTreeMap::new();
    let mut items = Vec::new();
    for p in BANK.iter() {
        *families.entry(p.group.as_str()).or_default() += 1;
        items.push(Item::new(&p.name, &p.group, None));
    }
    for (i, name) in lab::NAMES.iter().enumerate().rev() {
        items.push(Item::new(name, lab::category(i), Some(i)));
    }
    let names = items.iter().enumerate().map(|(i, p)| (p.name, i)).collect();
    Catalog {
        keys: items.iter().map(|p| p.key.clone()).collect(),
        items,
        families,
        names,
    }
});

#[derive(Default)]
pub(super) struct Results {
    pub filter: Filter,
    pub query: String,
    pub hits: Vec<usize>,
    pub stars: BTreeSet<String>,
    pub recent: Vec<usize>,
    pub last: Option<usize>,
}
impl Results {
    pub fn refresh(&mut self, items: &[Item]) {
        self.hits.clear();
        let lower = self.query.to_lowercase();
        let words: Vec<_> = lower.split_whitespace().collect();
        let matches = |p: &Item| words.iter().all(|word| p.search.contains(word));
        if self.filter == Filter::Recent {
            self.hits.extend(
                self.recent
                    .iter()
                    .copied()
                    .filter(|&id| matches(&items[id])),
            );
            return;
        }
        self.hits
            .extend(items.iter().enumerate().filter_map(|(i, p)| {
                let included = match self.filter {
                    Filter::All => true,
                    Filter::Stars => self.stars.contains(&p.key),
                    Filter::Factory => p.factory.is_some(),
                    Filter::Family(group) => p.factory.is_none() && p.group == group,
                    Filter::Recent => false,
                };
                (included && matches(p)).then_some(i)
            }));
        // Factory programs lead All, independent of their stable program numbers.
        if self.filter == Filter::All {
            let local = self.hits.partition_point(|&i| items[i].factory.is_none());
            self.hits.rotate_left(local);
        }
    }
    pub fn picked(&mut self, id: usize) {
        self.last = Some(id);
        // A playing row must not jump to the top while browsing history.
        self.recent.retain(|&v| v != id);
        self.recent.insert(0, id);
        self.recent.truncate(32);
    }
    pub fn position(&self, current: Option<usize>) -> Option<usize> {
        current.and_then(|i| self.hits.iter().position(|v| *v == i))
    }
    pub fn step(&self, current: Option<usize>, delta: isize) -> Option<usize> {
        let len = self.hits.len();
        if len == 0 {
            return None;
        }
        let index = match self.position(current) {
            Some(n) => (n as isize + delta).rem_euclid(len as isize) as usize,
            None if delta < 0 => len - 1,
            None => 0,
        };
        Some(self.hits[index])
    }
}

fn stars_path() -> Option<PathBuf> {
    std::env::var_os("HOME")
        .map(|home| PathBuf::from(home).join(".local/share/sevenpitch/lab440/favorites.tsv"))
}
fn load(file: &Path) -> io::Result<BTreeSet<String>> {
    match fs::read_to_string(file) {
        Ok(text) => Ok(text.lines().map(str::to_owned).collect()),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(BTreeSet::new()),
        Err(e) => Err(e),
    }
}
pub(super) fn favorites() -> BTreeSet<String> {
    stars_path()
        .and_then(|file| load(&file).ok())
        .unwrap_or_default()
}
pub(super) fn save_star(key: &str, starred: bool) -> io::Result<()> {
    let path = stars_path().ok_or_else(|| io::Error::other("HOME unavailable"))?;
    change_star(&path, key, starred)
}
fn change_star(path: &Path, key: &str, starred: bool) -> io::Result<()> {
    use std::io::Write;
    let dir = path
        .parent()
        .ok_or_else(|| io::Error::other("No favorites directory"))?;
    fs::create_dir_all(dir)?;
    // Both the embedded editor and Jap can have a bank open at once.
    let lock = fs::File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(path.with_extension("lock"))?;
    lock.lock()?;
    let mut stars = load(path)?;
    if starred {
        stars.insert(key.into());
    } else {
        stars.remove(key);
    }
    let tmp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut out = fs::File::create(&tmp)?;
    for s in stars {
        writeln!(out, "{s}")?;
    }
    out.sync_all()?;
    drop(out);
    fs::rename(tmp, path)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixtures() -> [Item; 4] {
        [
            Item::new("Night Sub", "Bass", None),
            Item::new("Night Light", "Keys", None),
            Item::new("Sub Lunar", "Bass", None),
            Item::new("Lab 440 · Brisa", "Trap · 808", Some(1)),
        ]
    }
    #[test]
    fn filters_intersect_and_arrows_never_escape() {
        let mut r = Results {
            query: "  SUB bass ".into(),
            ..Default::default()
        };
        r.refresh(&fixtures());
        assert_eq!(r.hits, [0, 2]);
        assert_eq!(r.step(Some(0), -1), Some(2));
        assert_eq!(r.step(Some(2), 1), Some(0));
        assert_eq!(r.step(Some(1), 1), Some(0));
        assert_eq!(r.step(None, -1), Some(2));
        r.filter = Filter::Family("Keys");
        r.refresh(&fixtures());
        assert_eq!(r.step(Some(0), 1), None);
        r.filter = Filter::Factory;
        r.query = "808 brisa".into();
        r.refresh(&fixtures());
        assert_eq!(r.hits, [3]);
    }
    #[test]
    fn recent_stays_in_place_during_audition() {
        let mut r = Results::default();
        for id in [1, 2, 1, 3] {
            r.picked(id)
        }
        r.filter = Filter::Recent;
        r.refresh(&fixtures());
        assert_eq!(r.hits, [3, 1, 2]);
        r.picked(2);
        assert_eq!(r.hits, [3, 1, 2]);
        r.refresh(&fixtures());
        assert_eq!(r.hits, [2, 3, 1]);
    }
    #[test]
    fn favorites_round_trip_by_identity_across_resorts() {
        let mut items = fixtures();
        let dir = std::env::temp_dir().join(format!("lab440-stars-{}", std::process::id()));
        let file = dir.join("stars.tsv");
        change_star(&file, &items[0].key, true).unwrap();
        change_star(&file, &items[2].key, true).unwrap();
        change_star(&file, &items[0].key, false).unwrap();
        items.swap(1, 2);
        let mut r = Results {
            filter: Filter::Stars,
            stars: load(&file).unwrap(),
            ..Default::default()
        };
        r.refresh(&items);
        assert_eq!(r.hits, [1]);
        fs::remove_file(file).unwrap();
        fs::remove_file(dir.join("stars.lock")).unwrap();
        fs::remove_dir(dir).unwrap();
    }
}

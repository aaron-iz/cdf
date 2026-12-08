pub mod shell;
pub mod ui;

use anyhow::{Context, Result, bail, ensure};
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Favorite {
    pub name: String,
    pub path: String,
}

pub fn config_path() -> Result<PathBuf> {
    if let Some(path) = std::env::var_os("CDF_CONFIG") {
        return Ok(path.into());
    }
    Ok(dirs::config_dir()
        .context("Cannot locate config directory; set CDF_CONFIG or use --config")?
        .join("cdf")
        .join("favorites.json"))
}

pub struct Store {
    pub path: PathBuf,
}

impl Store {
    pub fn load(&self) -> Result<Vec<Favorite>> {
        let bytes = match fs::read(&self.path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
            Err(error) => return Err(error).context("Cannot read favorites"),
        };
        let bytes = bytes.strip_prefix(&[0xef, 0xbb, 0xbf]).unwrap_or(&bytes);
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Legacy {
            List(Vec<Favorite>),
            Single(Favorite),
        }
        let data = serde_json::from_slice::<Legacy>(bytes).with_context(|| {
            format!(
                "Invalid favorites in {}; file left untouched",
                self.path.display()
            )
        })?;
        Ok(match data {
            Legacy::List(items) => items,
            Legacy::Single(item) => vec![item],
        })
    }

    fn lock(&self) -> Result<File> {
        let parent = self.parent();
        fs::create_dir_all(parent).context("Cannot create config directory")?;
        let mut lock_path = self.path.as_os_str().to_os_string();
        lock_path.push(".lock");
        let lock = OpenOptions::new()
            .create(true)
            .truncate(false)
            .read(true)
            .write(true)
            .open(PathBuf::from(lock_path))
            .context("Cannot open favorites lock")?;
        lock.lock_exclusive().context("Cannot lock favorites")?;
        Ok(lock)
    }

    fn parent(&self) -> &Path {
        self.path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."))
    }

    fn write(&self, items: &[Favorite]) -> Result<()> {
        let mut file = tempfile::NamedTempFile::new_in(self.parent())
            .context("Cannot create temporary favorites file")?;
        if let Ok(metadata) = fs::metadata(&self.path) {
            file.as_file().set_permissions(metadata.permissions())?;
        }
        serde_json::to_writer_pretty(&mut file, items)?;
        file.write_all(b"\n")?;
        file.as_file().sync_all()?;
        file.persist(&self.path)
            .context("Cannot atomically replace favorites")?;
        Ok(())
    }

    pub fn update(&self, edit: impl FnOnce(&mut Vec<Favorite>) -> Result<()>) -> Result<()> {
        let _lock = self.lock()?;
        let mut items = self.load()?;
        edit(&mut items)?;
        self.write(&items)
    }

    pub fn save_if_unchanged(&self, before: &[Favorite], after: &[Favorite]) -> Result<()> {
        let _lock = self.lock()?;
        ensure!(
            self.load()? == before,
            "Favorites changed in another process; quit and reopen the manager before saving"
        );
        self.write(after)
    }
}

pub fn index(index: usize, len: usize) -> Result<usize> {
    ensure!(index > 0 && index <= len, "Index must be in 1..={len}");
    Ok(index - 1)
}

pub fn validated_name(name: &str) -> Result<&str> {
    let name = name.trim();
    ensure!(!name.is_empty(), "Name cannot be empty");
    ensure!(
        !name.chars().any(char::is_control),
        "Name cannot contain control characters"
    );
    Ok(name)
}

pub fn validated_favorite(name: &str, path: &str) -> Result<Favorite> {
    let name = validated_name(name)?;
    ensure!(!path.is_empty(), "Path cannot be empty");
    let expanded = if path == "~" {
        dirs::home_dir().context("Cannot locate home directory")?
    } else if let Some(rest) = path.strip_prefix("~/").or_else(|| path.strip_prefix("~\\")) {
        dirs::home_dir()
            .context("Cannot locate home directory")?
            .join(rest)
    } else {
        PathBuf::from(path)
    };
    ensure!(expanded.is_dir(), "Not a directory: {}", expanded.display());
    let path = expanded
        .canonicalize()
        .with_context(|| format!("Cannot resolve directory: {}", expanded.display()))?;
    let path = path.to_str().context("Directory path is not valid UTF-8")?;
    ensure!(
        !path.chars().any(char::is_control),
        "Path cannot contain control characters"
    );
    Ok(Favorite {
        name: name.into(),
        path: path.into(),
    })
}

pub fn add(items: &mut Vec<Favorite>, item: Favorite, position: Option<usize>) -> Result<()> {
    ensure!(
        !items.iter().any(|f| f.name == item.name),
        "A favorite named '{}' already exists",
        item.name
    );
    let at = index(position.unwrap_or(items.len() + 1), items.len() + 1)?;
    items.insert(at, item);
    Ok(())
}

pub fn edit(items: &mut [Favorite], at: usize, item: Favorite) -> Result<()> {
    let at = index(at, items.len())?;
    ensure!(
        !items
            .iter()
            .enumerate()
            .any(|(i, f)| i != at && f.name == item.name),
        "A favorite named '{}' already exists",
        item.name
    );
    items[at] = item;
    Ok(())
}

pub fn move_item(items: &mut Vec<Favorite>, from: usize, to: usize) -> Result<()> {
    let from = index(from, items.len())?;
    let to = index(to, items.len())?;
    let item = items.remove(from);
    items.insert(to, item);
    Ok(())
}

pub fn reorder(items: &mut Vec<Favorite>, order: &[usize]) -> Result<()> {
    ensure!(
        order.len() == items.len(),
        "Provide every index exactly once ({} entries)",
        items.len()
    );
    let mut seen = vec![false; items.len()];
    let mut next = Vec::with_capacity(items.len());
    for &at in order {
        let i = index(at, items.len())?;
        if seen[i] {
            bail!("Duplicate index: {at}");
        }
        seen[i] = true;
        next.push(items[i].clone());
    }
    *items = next;
    Ok(())
}

pub fn selected_path(items: &[Favorite], at: usize) -> Result<&str> {
    let item = &items[index(at, items.len())?];
    ensure!(
        Path::new(&item.path).is_dir(),
        "Favorite '{}' points to a missing directory: {}",
        item.name,
        item.path
    );
    ensure!(
        !item.path.chars().any(char::is_control),
        "Directory path contains unsupported control characters"
    );
    Ok(&item.path)
}

pub fn visible(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_control() { '\u{fffd}' } else { c })
        .collect()
}

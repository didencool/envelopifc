//! Ядро застосунку: усе, що потрібно будь-якому інтерфейсу (CLI, GUI, веб,
//! Android), але без жодного коду відображення.

use envelopifc_ifc::Node;
use envelopifc_step::{ParseError, StepFile};
use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};

#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    Parse(ParseError),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "помилка читання файлу: {e}"),
            Error::Parse(e) => write!(f, "помилка розбору: {e}"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

impl From<ParseError> for Error {
    fn from(e: ParseError) -> Self {
        Error::Parse(e)
    }
}

/// Опис однієї сутності для панелі властивостей.
#[derive(Debug, Clone)]
pub struct EntityInfo {
    pub id: u64,
    pub ifc_type: String,
    pub attributes: Vec<String>,
}

/// Відкритий документ.
pub struct Document {
    pub path: Option<PathBuf>,
    pub file: StepFile,
    pub tree: Option<Node>,
}

impl Document {
    pub fn from_text(src: &str) -> Result<Self, Error> {
        let file = envelopifc_step::parse(src)?;
        let tree = envelopifc_ifc::spatial_tree(&file);
        Ok(Self { path: None, file, tree })
    }

    pub fn open(path: impl AsRef<Path>) -> Result<Self, Error> {
        let bytes = std::fs::read(path.as_ref())?;
        let mut doc = Self::from_text(&String::from_utf8_lossy(&bytes))?;
        doc.path = Some(path.as_ref().to_path_buf());
        Ok(doc)
    }

    pub fn schema(&self) -> Option<String> {
        self.file.schema()
    }

    /// Кількість сутностей за типами, від найчисленніших.
    pub fn type_counts(&self) -> Vec<(String, usize)> {
        let mut m: BTreeMap<&str, usize> = BTreeMap::new();
        for e in self.file.entities.values() {
            *m.entry(&e.name).or_default() += 1;
        }
        let mut v: Vec<_> = m.into_iter().map(|(k, n)| (k.to_string(), n)).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        v
    }

    pub fn describe(&self, id: u64) -> Option<EntityInfo> {
        let e = self.file.entities.get(&id)?;
        Some(EntityInfo {
            id,
            ifc_type: e.name.clone(),
            attributes: e.attrs.iter().map(|a| a.to_string()).collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_sample() {
        let doc = Document::from_text(include_str!("../../../examples/sample.ifc")).unwrap();
        assert_eq!(doc.schema().as_deref(), Some("IFC4"));
        assert!(doc.type_counts().contains(&("IFCWALL".to_string(), 2)));
        assert_eq!(doc.describe(7).unwrap().ifc_type, "IFCDOOR");
    }
}

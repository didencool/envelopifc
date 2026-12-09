//! Ядро застосунку: усе, що потрібно будь-якому інтерфейсу (CLI, GUI, веб,
//! Android), але без жодного коду відображення.
//!
//! `Document::open` сам визначає формат файлу й повертає нейтральний `Project`.

pub use envelopifc_model as model;
use envelopifc_model::Project;
use envelopifc_step::StepFile;
use std::fmt;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Ifc,
    CreaBimJson,
}

#[derive(Debug)]
pub enum Error {
    Io(std::io::Error),
    Ifc(envelopifc_step::ParseError),
    CreaBim(envelopifc_creabim::Error),
    /// Формат відомий, але ще не підтримується (з поясненням).
    Unsupported(String),
    UnknownFormat,
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Io(e) => write!(f, "помилка читання файлу: {e}"),
            Error::Ifc(e) => write!(f, "помилка розбору IFC: {e}"),
            Error::CreaBim(e) => write!(f, "помилка розбору CreaBIM: {e}"),
            Error::Unsupported(s) => write!(f, "{s}"),
            Error::UnknownFormat => write!(f, "невідомий формат файлу (очікується .ifc або .json CreaBIM)"),
        }
    }
}

impl std::error::Error for Error {}

impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        Error::Io(e)
    }
}

/// Визначити формат за розширенням, а якщо воно не допомагає — за початком тексту.
pub fn detect_format(path: Option<&Path>, text: &str) -> Option<Format> {
    let name = path.and_then(|p| p.file_name()).and_then(|n| n.to_str()).map(str::to_lowercase);
    if let Some(n) = &name {
        if n.ends_with(".ifc") {
            return Some(Format::Ifc);
        }
        if n.ends_with(".json") {
            return Some(Format::CreaBimJson);
        }
    }
    let t = text.trim_start_matches('\u{feff}').trim_start();
    if t.starts_with("ISO-10303-21") {
        Some(Format::Ifc)
    } else if t.starts_with('{') {
        Some(Format::CreaBimJson)
    } else {
        None
    }
}

/// Відкритий документ.
pub struct Document {
    pub path: Option<PathBuf>,
    pub format: Format,
    pub project: Project,
    /// Сирі STEP-дані — лише для IFC, для низькорівневого доступу.
    pub step: Option<StepFile>,
}

impl Document {
    pub fn from_text(src: &str, format: Format) -> Result<Self, Error> {
        match format {
            Format::Ifc => {
                let step = envelopifc_step::parse(src).map_err(Error::Ifc)?;
                let project = envelopifc_ifc::to_project(&step);
                Ok(Self { path: None, format, project, step: Some(step) })
            }
            Format::CreaBimJson => {
                let project = envelopifc_creabim::parse(src).map_err(Error::CreaBim)?;
                Ok(Self { path: None, format, project, step: None })
            }
        }
    }

    pub fn open(path: impl AsRef<Path>) -> Result<Self, Error> {
        let path = path.as_ref();
        let lower = path.to_string_lossy().to_lowercase();
        if lower.ends_with(".creabim") {
            return Err(Error::Unsupported(
                "файл .creabim — це база SQLite, її ще не підтримано; \
                 перетвори його командою `creabim export-json проєкт.creabim out.json`"
                    .into(),
            ));
        }
        let bytes = std::fs::read(path)?;
        let text = String::from_utf8_lossy(&bytes);
        let format = detect_format(Some(path), &text).ok_or(Error::UnknownFormat)?;
        let mut doc = Self::from_text(&text, format)?;
        doc.path = Some(path.to_path_buf());
        if doc.project.name.is_none() {
            doc.project.name = path
                .file_stem()
                .and_then(|s| s.to_str())
                .map(|s| s.trim_end_matches(".creabim").to_string());
        }
        Ok(doc)
    }

    /// Кількість вузлів і елементів за типами, від найчисленніших.
    pub fn kind_counts(&self) -> Vec<(String, usize)> {
        self.project.kind_counts()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_ifc_sample() {
        let src = include_str!("../../../examples/sample.ifc");
        assert_eq!(detect_format(None, src), Some(Format::Ifc));
        let doc = Document::from_text(src, Format::Ifc).unwrap();
        assert_eq!(doc.project.format, "IFC4");
        assert!(doc.kind_counts().contains(&("IFCWALL".to_string(), 2)));
        assert_eq!(doc.project.find_item("7").unwrap().kind, "IFCDOOR");
    }

    #[test]
    fn opens_creabim_sample() {
        let src = include_str!("../../../examples/small-house.json");
        assert_eq!(detect_format(None, src), Some(Format::CreaBimJson));
        let doc = Document::from_text(src, Format::CreaBimJson).unwrap();
        assert!(doc.kind_counts().contains(&("Wall".to_string(), 7)));
        assert_eq!(doc.project.find_item("Sofa").unwrap().kind, "Object");
    }

    #[test]
    fn sqlite_creabim_is_explained() {
        assert!(matches!(Document::open("x.creabim"), Err(Error::Unsupported(_))));
    }
}

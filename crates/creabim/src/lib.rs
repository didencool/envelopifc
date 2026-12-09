//! Читач формату CreaBIM JSON (`*.creabim.json`, напр. `examples/small-house.json`
//! з репозиторію CreaBIM). Формат описано в `docs/json-format.md` CreaBIM.
//!
//! Це переглядач, а не валідатор: читає файл як загальний JSON, тож невідомі
//! поля не ламають розбір, а нові поля формату видно у властивостях автоматично.
//! Код CreaBIM (GPL-3.0) тут не використовується — лише опис формату.

use envelopifc_model::{Item, Node, Project, Prop};
use serde_json::{Map, Value};
use std::collections::HashMap;
use std::fmt;

/// Версія формату, яку вміє читати цей крейт.
pub const SUPPORTED_VERSION: i64 = 1;

#[derive(Debug)]
pub enum Error {
    Json(serde_json::Error),
    NotAnObject,
    MissingVersion,
    UnsupportedVersion(i64),
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Json(e) => write!(f, "некоректний JSON: {e}"),
            Error::NotAnObject => write!(f, "на верхньому рівні очікувався JSON-об'єкт"),
            Error::MissingVersion => write!(f, "немає обов'язкового поля `version`"),
            Error::UnsupportedVersion(v) => {
                write!(f, "версія формату {v} новіша за підтримувану ({SUPPORTED_VERSION})")
            }
        }
    }
}

impl std::error::Error for Error {}

impl From<serde_json::Error> for Error {
    fn from(e: serde_json::Error) -> Self {
        Error::Json(e)
    }
}

type Obj = Map<String, Value>;

/// Списки елементів, що стоять на рівні (ключ у файлі, назва типу).
const LEVEL_LISTS: [(&str, &str); 11] = [
    ("walls", "Wall"),
    ("slabs", "Slab"),
    ("roofs", "Roof"),
    ("columns", "Column"),
    ("beams", "Beam"),
    ("stairs", "Stair"),
    ("railings", "Railing"),
    ("parts", "Part"),
    ("site", "Site element"),
    ("objects", "Object"),
    ("rooms", "Room"),
];

/// Списки, що не належать рівню: показуються окремими групами.
const GROUP_LISTS: [(&str, &str, &str); 6] = [
    ("types", "Type", "Types"),
    ("materials", "Material", "Materials"),
    ("assemblies", "Assembly", "Assemblies"),
    ("grids", "Grid", "Grids"),
    ("views", "View", "Views"),
    ("sheets", "Sheet", "Sheets"),
];

fn objects<'a>(root: &'a Obj, key: &str) -> Vec<&'a Obj> {
    root.get(key)
        .and_then(Value::as_array)
        .map(|a| a.iter().filter_map(Value::as_object).collect())
        .unwrap_or_default()
}

fn str_of<'a>(o: &'a Obj, key: &str) -> Option<&'a str> {
    o.get(key).and_then(Value::as_str)
}

fn show(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn make_item(o: &Obj, kind: &str) -> Option<Item> {
    let id = str_of(o, "id")?;
    let mut it = Item::new(id, kind);
    it.name = Some(str_of(o, "name").unwrap_or(id).to_string());
    it.props = o
        .iter()
        .filter(|(k, _)| !matches!(k.as_str(), "id" | "name"))
        .map(|(k, v)| Prop::new(k, show(v)))
        .collect();
    Some(it)
}

/// Збирає рівні та розкладає елементи по них.
struct Builder {
    levels: Vec<Node>,
    index: HashMap<String, usize>,
    unplaced: Vec<Item>,
}

impl Builder {
    fn place(&mut self, level: Option<&str>, item: Item) {
        match level.and_then(|l| self.index.get(l)) {
            Some(&i) => self.levels[i].items.push(item),
            None => self.unplaced.push(item),
        }
    }
}

pub fn parse(src: &str) -> Result<Project, Error> {
    let doc: Value = serde_json::from_str(src)?;
    let root = doc.as_object().ok_or(Error::NotAnObject)?;
    let version = root.get("version").and_then(Value::as_i64).ok_or(Error::MissingVersion)?;
    if version > SUPPORTED_VERSION {
        return Err(Error::UnsupportedVersion(version));
    }

    // Рівні — від нижчого до вищого.
    let mut level_objs = objects(root, "levels");
    level_objs.sort_by(|a, b| {
        let e = |o: &Obj| o.get("elevation").and_then(Value::as_f64).unwrap_or(0.0);
        e(a).total_cmp(&e(b))
    });
    let mut b = Builder { levels: Vec::new(), index: HashMap::new(), unplaced: Vec::new() };
    for o in level_objs {
        let Some(id) = str_of(o, "id") else { continue };
        let mut n = Node::new(id, "Level");
        n.name = Some(str_of(o, "name").unwrap_or(id).to_string());
        n.props = o
            .iter()
            .filter(|(k, _)| !matches!(k.as_str(), "id" | "name"))
            .map(|(k, v)| Prop::new(k, show(v)))
            .collect();
        b.index.insert(id.to_string(), b.levels.len());
        b.levels.push(n);
    }

    // Прорізи прив'язані до стіни (або покрівлі), тож рівень беремо з господаря.
    let mut host_level: HashMap<&str, &str> = HashMap::new();
    for key in ["walls", "roofs"] {
        for o in objects(root, key) {
            if let (Some(id), Some(l)) = (str_of(o, "id"), str_of(o, "level")) {
                host_level.insert(id, l);
            }
        }
    }

    for (key, kind) in LEVEL_LISTS {
        for o in objects(root, key) {
            if let Some(item) = make_item(o, kind) {
                b.place(str_of(o, "level"), item);
            }
        }
    }
    for o in objects(root, "openings") {
        let kind = match str_of(o, "kind") {
            Some("door") => "Door",
            Some("window") => "Window",
            _ => "Opening",
        };
        if let Some(item) = make_item(o, kind) {
            let level = str_of(o, "wall").and_then(|w| host_level.get(w)).copied();
            b.place(level, item);
        }
    }

    let mut project_root = Node::new("project", "Project");
    project_root.children = b.levels;
    for (key, kind, title) in GROUP_LISTS {
        let items: Vec<Item> = objects(root, key).into_iter().filter_map(|o| make_item(o, kind)).collect();
        if !items.is_empty() {
            let mut g = Node::new(format!("group:{key}"), "Group");
            g.name = Some(title.to_string());
            g.items = items;
            project_root.children.push(g);
        }
    }
    project_root.items = b.unplaced;

    let units = str_of(root, "units").unwrap_or("m");
    Ok(Project {
        format: format!("CreaBIM JSON v{version}"),
        name: None,
        info: vec![
            Prop::new("Format", "CreaBIM JSON"),
            Prop::new("Version", version.to_string()),
            Prop::new("Units", units),
        ],
        root: project_root,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn house() -> Project {
        parse(include_str!("../../../examples/small-house.json")).unwrap()
    }

    fn level<'a>(p: &'a Project, id: &str) -> &'a Node {
        p.root.children.iter().find(|n| n.id == id).unwrap()
    }

    #[test]
    fn reads_levels_in_order() {
        let p = house();
        assert_eq!(p.format, "CreaBIM JSON v1");
        let ids: Vec<_> =
            p.root.children.iter().filter(|n| n.kind == "Level").map(|n| n.id.as_str()).collect();
        assert_eq!(ids, ["Site", "Ground Floor", "Roof"]);
    }

    #[test]
    fn places_elements_on_their_levels() {
        let p = house();
        let ground = level(&p, "Ground Floor");
        let walls = ground.items.iter().filter(|i| i.kind == "Wall").count();
        assert_eq!(walls, 6);
        assert!(level(&p, "Site").items.iter().any(|i| i.id == "Garden wall"));
        // двері беруть рівень зі своєї стіни
        let door = p.find_item("Front door").unwrap();
        assert_eq!(door.kind, "Door");
        assert!(ground.items.iter().any(|i| i.id == "Front door"));
    }

    #[test]
    fn keeps_properties() {
        let p = house();
        let wall = p.find_item("South wall").unwrap();
        assert!(wall.props.iter().any(|x| x.name == "type" && x.value == "Exterior wall"));
        assert!(wall.props.iter().any(|x| x.name == "start" && x.value == "[0,0]"));
    }

    #[test]
    fn refuses_newer_version() {
        assert!(matches!(parse(r#"{"version": 2}"#), Err(Error::UnsupportedVersion(2))));
        assert!(matches!(parse("{}"), Err(Error::MissingVersion)));
    }
}

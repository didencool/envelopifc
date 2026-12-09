//! IFC-рівень поверх STEP: будуємо просторову структуру
//! Project → Site → Building → Storey → елементи.
//!
//! Тут немає ні UI, ні геометрії — лише дані.

use envelopifc_step::{Entity, StepFile, Value};
use std::collections::HashMap;

#[derive(Debug, Clone)]
pub struct Element {
    pub id: u64,
    pub ifc_type: String,
    pub name: Option<String>,
}

#[derive(Debug, Clone)]
pub struct Node {
    pub id: u64,
    pub ifc_type: String,
    pub name: Option<String>,
    /// Вкладені просторові об'єкти (через `IfcRelAggregates`)
    pub children: Vec<Node>,
    /// Елементи, що лежать у цьому просторі (через `IfcRelContainedInSpatialStructure`)
    pub elements: Vec<Element>,
}

/// `Name` — третій атрибут усіх нащадків `IfcRoot`
/// (GlobalId, OwnerHistory, Name, Description, ...).
pub fn name_of(e: &Entity) -> Option<String> {
    e.attrs.get(2).and_then(|v| v.as_str()).map(String::from)
}

pub fn spatial_tree(file: &StepFile) -> Option<Node> {
    // IfcRelAggregates: (.., RelatingObject, RelatedObjects)
    let mut aggregates: HashMap<u64, Vec<u64>> = HashMap::new();
    for e in file.entities_of("IFCRELAGGREGATES") {
        if let (Some(parent), Some(kids)) =
            (e.attrs.get(4).and_then(Value::as_id), e.attrs.get(5).and_then(Value::as_list))
        {
            aggregates.entry(parent).or_default().extend(kids.iter().filter_map(Value::as_id));
        }
    }

    // IfcRelContainedInSpatialStructure: (.., RelatedElements, RelatingStructure)
    let mut contained: HashMap<u64, Vec<u64>> = HashMap::new();
    for e in file.entities_of("IFCRELCONTAINEDINSPATIALSTRUCTURE") {
        if let (Some(items), Some(space)) =
            (e.attrs.get(4).and_then(Value::as_list), e.attrs.get(5).and_then(Value::as_id))
        {
            contained.entry(space).or_default().extend(items.iter().filter_map(Value::as_id));
        }
    }

    let root = file.entities_of("IFCPROJECT").next()?;
    build(file, &aggregates, &contained, root.id, 0)
}

fn build(
    file: &StepFile,
    aggregates: &HashMap<u64, Vec<u64>>,
    contained: &HashMap<u64, Vec<u64>>,
    id: u64,
    depth: usize,
) -> Option<Node> {
    if depth > 64 {
        return None; // захист від циклів у пошкоджених файлах
    }
    let e = file.entities.get(&id)?;
    let children = aggregates
        .get(&id)
        .map(|ids| {
            ids.iter().filter_map(|&c| build(file, aggregates, contained, c, depth + 1)).collect()
        })
        .unwrap_or_default();
    let elements = contained
        .get(&id)
        .map(|ids| {
            ids.iter()
                .filter_map(|i| file.entities.get(i))
                .map(|e| Element { id: e.id, ifc_type: e.name.clone(), name: name_of(e) })
                .collect()
        })
        .unwrap_or_default();
    Some(Node { id, ifc_type: e.name.clone(), name: name_of(e), children, elements })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_tree_from_sample() {
        let src = include_str!("../../../examples/sample.ifc");
        let file = envelopifc_step::parse(src).unwrap();
        let root = spatial_tree(&file).unwrap();
        assert_eq!(root.name.as_deref(), Some("Тестовий проєкт"));
        let storey = &root.children[0].children[0].children[0];
        assert_eq!(storey.name.as_deref(), Some("Поверх 1"));
        assert_eq!(storey.elements.len(), 3);
        assert_eq!(storey.elements[0].name.as_deref(), Some("Стіна 1"));
    }
}

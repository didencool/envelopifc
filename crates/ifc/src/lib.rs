//! Читач IFC: з STEP-файлу будує нейтральну модель
//! Project → Site → Building → Storey → елементи.
//!
//! Тут немає ні UI, ні геометрії — лише дані.

use envelopifc_model::{Item, Node, Project, Prop};
use envelopifc_step::{Entity, StepFile, Value};
use std::collections::HashMap;

/// `Name` — третій атрибут усіх нащадків `IfcRoot`
/// (GlobalId, OwnerHistory, Name, Description, ...).
pub fn name_of(e: &Entity) -> Option<String> {
    e.attrs.get(2).and_then(|v| v.as_str()).map(String::from)
}

fn props_of(e: &Entity) -> Vec<Prop> {
    let mut p = Vec::new();
    if let Some(g) = e.attrs.first().and_then(|v| v.as_str()) {
        p.push(Prop::new("GlobalId", g));
    }
    if let Some(d) = e.attrs.get(3).and_then(|v| v.as_str()) {
        p.push(Prop::new("Description", d));
    }
    p
}

/// Весь IFC-файл як нейтральний проєкт.
pub fn to_project(file: &StepFile) -> Project {
    let schema = file.schema().unwrap_or_else(|| "IFC".to_string());
    let root = spatial_tree(file).unwrap_or_else(|| Node::new("0", "IFCPROJECT"));
    Project {
        format: schema.clone(),
        name: root.name.clone(),
        info: vec![
            Prop::new("Schema", schema),
            Prop::new("Entities", file.entities.len().to_string()),
        ],
        root,
    }
}

/// Просторова структура проєкту (`IfcProject` і все, що в ньому).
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
    let mut node = Node::new(id.to_string(), e.name.clone());
    node.name = name_of(e);
    node.props = props_of(e);
    if let Some(ids) = aggregates.get(&id) {
        node.children =
            ids.iter().filter_map(|&c| build(file, aggregates, contained, c, depth + 1)).collect();
    }
    if let Some(ids) = contained.get(&id) {
        node.items = ids
            .iter()
            .filter_map(|i| file.entities.get(i))
            .map(|e| {
                let mut it = Item::new(e.id.to_string(), e.name.clone());
                it.name = name_of(e);
                it.props = props_of(e);
                it
            })
            .collect();
    }
    Some(node)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_tree_from_sample() {
        let src = include_str!("../../../examples/sample.ifc");
        let file = envelopifc_step::parse(src).unwrap();
        let project = to_project(&file);
        assert_eq!(project.format, "IFC4");
        let root = &project.root;
        assert_eq!(root.name.as_deref(), Some("Тестовий проєкт"));
        let storey = &root.children[0].children[0].children[0];
        assert_eq!(storey.name.as_deref(), Some("Поверх 1"));
        assert_eq!(storey.items.len(), 3);
        assert_eq!(storey.items[0].name.as_deref(), Some("Стіна 1"));
        assert_eq!(storey.items[0].props[0].name, "GlobalId");
    }
}

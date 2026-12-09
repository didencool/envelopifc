use envelopifc_core::Document;
use envelopifc_ifc::Node;

fn print_node(n: &Node, depth: usize) {
    let pad = "  ".repeat(depth);
    println!("{pad}{} #{} {}", n.ifc_type, n.id, n.name.as_deref().unwrap_or(""));
    for el in &n.elements {
        println!("{pad}  · {} #{} {}", el.ifc_type, el.id, el.name.as_deref().unwrap_or(""));
    }
    for c in &n.children {
        print_node(c, depth + 1);
    }
}

fn main() {
    let Some(path) = std::env::args().nth(1) else {
        eprintln!("Використання: envelopifc <файл.ifc>");
        std::process::exit(2);
    };
    let doc = match Document::open(&path) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };

    println!("Схема: {}", doc.schema().unwrap_or_else(|| "невідома".into()));
    println!("Сутностей: {}", doc.file.entities.len());
    println!("\nНайчисленніші типи:");
    for (name, n) in doc.type_counts().iter().take(10) {
        println!("  {n:>7}  {name}");
    }
    println!("\nСтруктура:");
    match &doc.tree {
        Some(root) => print_node(root, 0),
        None => println!("  (IfcProject не знайдено)"),
    }
}

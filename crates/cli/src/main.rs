use envelopifc_core::Document;
use envelopifc_core::model::{Item, Node};

fn label(kind: &str, id: &str, name: Option<&str>) -> String {
    match name {
        Some(n) if n != id => format!("{kind} {n} [{id}]"),
        _ => format!("{kind} [{id}]"),
    }
}

fn print_node(n: &Node, depth: usize) {
    let pad = "  ".repeat(depth);
    println!("{pad}{}", label(&n.kind, &n.id, n.name.as_deref()));
    for it in &n.items {
        println!("{pad}  · {}", label(&it.kind, &it.id, it.name.as_deref()));
    }
    for c in &n.children {
        print_node(c, depth + 1);
    }
}

fn print_props(kind: &str, id: &str, name: Option<&str>, props: &[envelopifc_core::model::Prop]) {
    println!("{}", label(kind, id, name));
    for p in props {
        println!("  {:<16} {}", p.name, p.value);
    }
}

fn main() {
    let mut args = std::env::args().skip(1);
    let Some(path) = args.next() else {
        eprintln!("Використання: envelopifc <файл.ifc|файл.json> [id елемента]");
        std::process::exit(2);
    };
    let doc = match Document::open(&path) {
        Ok(d) => d,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(1);
        }
    };
    let project = &doc.project;

    // Другий аргумент — id елемента чи вузла: показати його властивості.
    if let Some(id) = args.next() {
        if let Some(it) = project.find_item(&id) {
            let it: &Item = it;
            print_props(&it.kind, &it.id, it.name.as_deref(), &it.props);
        } else if let Some(n) = project.find_node(&id) {
            print_props(&n.kind, &n.id, n.name.as_deref(), &n.props);
        } else {
            eprintln!("Нічого не знайдено за id «{id}»");
            std::process::exit(1);
        }
        return;
    }

    println!("Формат: {}", project.format);
    if let Some(name) = &project.name {
        println!("Проєкт: {name}");
    }
    for p in &project.info {
        println!("{}: {}", p.name, p.value);
    }
    println!("\nНайчисленніші типи:");
    for (kind, n) in doc.kind_counts().iter().take(10) {
        println!("  {n:>5}  {kind}");
    }
    println!("\nСтруктура:");
    print_node(&project.root, 0);
}

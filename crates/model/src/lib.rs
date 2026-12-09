//! Нейтральна модель проєкту. Читачі форматів (IFC, CreaBIM, ...) перетворюють
//! свої файли на `Project`, а інтерфейси та конвертери працюють лише з нею.
//!
//! Без залежностей і без жодного знання про файли чи UI.

/// Властивість «назва: значення» (все як текст — для показу в панелі властивостей).
#[derive(Debug, Clone, PartialEq)]
pub struct Prop {
    pub name: String,
    pub value: String,
}

impl Prop {
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Self {
        Self { name: name.into(), value: value.into() }
    }
}

/// Окремий елемент: стіна, двері, плита, кімната...
#[derive(Debug, Clone)]
pub struct Item {
    pub id: String,
    pub kind: String,
    pub name: Option<String>,
    pub props: Vec<Prop>,
}

impl Item {
    pub fn new(id: impl Into<String>, kind: impl Into<String>) -> Self {
        Self { id: id.into(), kind: kind.into(), name: None, props: Vec::new() }
    }
}

/// Вузол дерева: проєкт, ділянка, будівля, поверх/рівень, група...
#[derive(Debug, Clone)]
pub struct Node {
    pub id: String,
    pub kind: String,
    pub name: Option<String>,
    pub props: Vec<Prop>,
    pub children: Vec<Node>,
    pub items: Vec<Item>,
}

impl Node {
    pub fn new(id: impl Into<String>, kind: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            kind: kind.into(),
            name: None,
            props: Vec::new(),
            children: Vec::new(),
            items: Vec::new(),
        }
    }

    fn visit<'a>(&'a self, on_node: &mut dyn FnMut(&'a Node), on_item: &mut dyn FnMut(&'a Item)) {
        on_node(self);
        for it in &self.items {
            on_item(it);
        }
        for c in &self.children {
            c.visit(on_node, on_item);
        }
    }
}

/// Відкритий проєкт у нейтральному вигляді.
#[derive(Debug, Clone)]
pub struct Project {
    /// Звідки він: `IFC4`, `CreaBIM JSON v1` ...
    pub format: String,
    pub name: Option<String>,
    /// Загальні відомості про файл (схема, одиниці, кількість сутностей...).
    pub info: Vec<Prop>,
    pub root: Node,
}

impl Project {
    pub fn find_node(&self, id: &str) -> Option<&Node> {
        let mut found = None;
        self.root.visit(
            &mut |n| {
                if found.is_none() && n.id == id {
                    found = Some(n);
                }
            },
            &mut |_| {},
        );
        found
    }

    pub fn find_item(&self, id: &str) -> Option<&Item> {
        let mut found = None;
        self.root.visit(
            &mut |_| {},
            &mut |it| {
                if found.is_none() && it.id == id {
                    found = Some(it);
                }
            },
        );
        found
    }

    /// Кількість вузлів та елементів за типами, від найчисленніших.
    pub fn kind_counts(&self) -> Vec<(String, usize)> {
        let mut m = std::collections::BTreeMap::<&str, usize>::new();
        let (mut nodes, mut items) = (Vec::new(), Vec::new());
        self.root.visit(&mut |n| nodes.push(n), &mut |i| items.push(i));
        for n in &nodes {
            *m.entry(&n.kind).or_default() += 1;
        }
        for i in &items {
            *m.entry(&i.kind).or_default() += 1;
        }
        let mut v: Vec<_> = m.into_iter().map(|(k, n)| (k.to_string(), n)).collect();
        v.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        v
    }
}

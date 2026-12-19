use crate::model::{ComponentId, ComponentNode, DesignDocument};
use crate::properties::PropertyValue;

pub trait Command: Send + Sync {
    fn execute(&self, doc: &mut DesignDocument);
    fn undo(&self, doc: &mut DesignDocument);
    fn description(&self) -> &str;
}

pub struct CommandHistory {
    undo_stack: Vec<Box<dyn Command>>,
    redo_stack: Vec<Box<dyn Command>>,
    max_size: usize,
}

impl CommandHistory {
    pub fn new() -> Self {
        Self {
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            max_size: 100,
        }
    }

    pub fn with_max_size(mut self, max_size: usize) -> Self {
        self.max_size = max_size;
        self
    }

    pub fn execute(&mut self, cmd: Box<dyn Command>, doc: &mut DesignDocument) {
        cmd.execute(doc);
        self.undo_stack.push(cmd);
        self.redo_stack.clear();

        if self.undo_stack.len() > self.max_size {
            self.undo_stack.remove(0);
        }
    }

    pub fn undo(&mut self, doc: &mut DesignDocument) -> bool {
        if let Some(cmd) = self.undo_stack.pop() {
            cmd.undo(doc);
            self.redo_stack.push(cmd);
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self, doc: &mut DesignDocument) -> bool {
        if let Some(cmd) = self.redo_stack.pop() {
            cmd.execute(doc);
            self.undo_stack.push(cmd);
            true
        } else {
            false
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo_count(&self) -> usize {
        self.undo_stack.len()
    }

    pub fn redo_count(&self) -> usize {
        self.redo_stack.len()
    }

    pub fn clear(&mut self) {
        self.undo_stack.clear();
        self.redo_stack.clear();
    }
}

impl Default for CommandHistory {
    fn default() -> Self {
        Self::new()
    }
}

pub struct AddComponentCommand {
    pub parent_id: Option<ComponentId>,
    pub node: ComponentNode,
    pub index: usize,
}

impl Command for AddComponentCommand {
    fn execute(&self, doc: &mut DesignDocument) {
        insert_node(&mut doc.root, self.parent_id, &self.node, self.index);
    }

    fn undo(&self, doc: &mut DesignDocument) {
        remove_node(&mut doc.root, self.node.id);
    }

    fn description(&self) -> &str {
        "Adicionar componente"
    }
}

pub struct RemoveComponentCommand {
    pub target_id: ComponentId,
    removed: std::sync::Mutex<Option<(ComponentNode, Option<ComponentId>, usize)>>,
}

impl RemoveComponentCommand {
    pub fn new(target_id: ComponentId) -> Self {
        Self {
            target_id,
            removed: std::sync::Mutex::new(None),
        }
    }
}

impl Command for RemoveComponentCommand {
    fn execute(&self, doc: &mut DesignDocument) {
        let parent_id = find_parent_id(&doc.root, self.target_id);
        if let Some((node, index)) = extract_node(&mut doc.root, self.target_id) {
            *self.removed.lock().unwrap() = Some((node, parent_id, index));
        }
    }

    fn undo(&self, doc: &mut DesignDocument) {
        if let Some((node, parent_id, index)) = self.removed.lock().unwrap().take() {
            insert_node(&mut doc.root, parent_id, &node, index);
        }
    }

    fn description(&self) -> &str {
        "Remover componente"
    }
}

pub struct MoveComponentCommand {
    pub target_id: ComponentId,
    pub new_parent_id: Option<ComponentId>,
    pub new_index: usize,
    original: std::sync::Mutex<Option<(ComponentNode, Option<ComponentId>, usize)>>,
}

impl MoveComponentCommand {
    pub fn new(target_id: ComponentId, new_parent_id: Option<ComponentId>, new_index: usize) -> Self {
        Self {
            target_id,
            new_parent_id,
            new_index,
            original: std::sync::Mutex::new(None),
        }
    }
}

impl Command for MoveComponentCommand {
    fn execute(&self, doc: &mut DesignDocument) {
        let old_parent = find_parent_id(&doc.root, self.target_id);
        if let Some((node, index)) = extract_node(&mut doc.root, self.target_id) {
            *self.original.lock().unwrap() = Some((node.clone(), old_parent, index));
            insert_node(&mut doc.root, self.new_parent_id, &node, self.new_index);
        }
    }

    fn undo(&self, doc: &mut DesignDocument) {
        remove_node(&mut doc.root, self.target_id);
        if let Some((node, parent_id, index)) = self.original.lock().unwrap().take() {
            insert_node(&mut doc.root, parent_id, &node, index);
        }
    }

    fn description(&self) -> &str {
        "Mover componente"
    }
}

pub struct ChangePropertyCommand {
    pub target_id: ComponentId,
    pub key: String,
    pub new_value: PropertyValue,
    old_value: std::sync::Mutex<Option<Option<PropertyValue>>>,
}

impl ChangePropertyCommand {
    pub fn new(target_id: ComponentId, key: String, new_value: PropertyValue) -> Self {
        Self {
            target_id,
            key,
            new_value,
            old_value: std::sync::Mutex::new(None),
        }
    }
}

impl Command for ChangePropertyCommand {
    fn execute(&self, doc: &mut DesignDocument) {
        if let Some(node) = find_node_mut(&mut doc.root, self.target_id) {
            let old = node.properties.remove(&self.key);
            node.properties.set(&self.key, self.new_value.clone());
            *self.old_value.lock().unwrap() = Some(old);
        }
    }

    fn undo(&self, doc: &mut DesignDocument) {
        if let Some(old) = self.old_value.lock().unwrap().take()
            && let Some(node) = find_node_mut(&mut doc.root, self.target_id)
        {
            node.properties.remove(&self.key);
            if let Some(val) = old {
                node.properties.set(&self.key, val);
            }
        }
    }

    fn description(&self) -> &str {
        "Alterar propriedade"
    }
}

fn find_node_mut(node: &mut ComponentNode, id: ComponentId) -> Option<&mut ComponentNode> {
    if node.id == id {
        return Some(node);
    }
    for child in &mut node.children {
        if let Some(found) = find_node_mut(child, id) {
            return Some(found);
        }
    }
    None
}

fn find_parent_id(node: &ComponentNode, target: ComponentId) -> Option<ComponentId> {
    for child in &node.children {
        if child.id == target {
            return Some(node.id);
        }
        if let Some(found) = find_parent_id(child, target) {
            return Some(found);
        }
    }
    None
}

fn extract_node(root: &mut ComponentNode, target: ComponentId) -> Option<(ComponentNode, usize)> {
    for (i, child) in root.children.iter().enumerate() {
        if child.id == target {
            let node = root.children.remove(i);
            return Some((node, i));
        }
    }
    for child in &mut root.children {
        if let Some(result) = extract_node(child, target) {
            return Some(result);
        }
    }
    None
}

fn remove_node(root: &mut ComponentNode, target: ComponentId) -> bool {
    if let Some(pos) = root.children.iter().position(|c| c.id == target) {
        root.children.remove(pos);
        return true;
    }
    for child in &mut root.children {
        if remove_node(child, target) {
            return true;
        }
    }
    false
}

fn insert_node(
    root: &mut ComponentNode,
    parent_id: Option<ComponentId>,
    node: &ComponentNode,
    index: usize,
) {
    let target = match parent_id {
        Some(id) => find_node_mut(root, id),
        None => Some(root),
    };
    if let Some(parent) = target {
        let idx = index.min(parent.children.len());
        parent.children.insert(idx, node.clone());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::*;

    fn make_doc() -> DesignDocument {
        DesignDocument::new("Test")
    }

    #[test]
    fn add_component_and_undo() {
        let mut doc = make_doc();
        let mut history = CommandHistory::new();

        let btn = ComponentNode::new(ComponentType::Button).with_name("btn");
        let cmd = Box::new(AddComponentCommand {
            parent_id: None,
            node: btn,
            index: 0,
        });

        history.execute(cmd, &mut doc);
        assert_eq!(doc.root.children.len(), 1);
        assert_eq!(doc.root.children[0].name.as_deref(), Some("btn"));

        history.undo(&mut doc);
        assert_eq!(doc.root.children.len(), 0);

        history.redo(&mut doc);
        assert_eq!(doc.root.children.len(), 1);
    }

    #[test]
    fn remove_component_and_undo() {
        let mut doc = make_doc();
        let btn = ComponentNode::new(ComponentType::Button).with_name("btn");
        let btn_id = btn.id;
        doc.root.children.push(btn);

        let mut history = CommandHistory::new();
        let cmd = Box::new(RemoveComponentCommand::new(btn_id));

        history.execute(cmd, &mut doc);
        assert_eq!(doc.root.children.len(), 0);

        history.undo(&mut doc);
        assert_eq!(doc.root.children.len(), 1);
        assert_eq!(doc.root.children[0].name.as_deref(), Some("btn"));
    }

    #[test]
    fn change_property_and_undo() {
        let mut doc = make_doc();
        let btn = ComponentNode::new(ComponentType::Button)
            .with_name("btn")
            .with_property("label", PropertyValue::String("Old".into()));
        let btn_id = btn.id;
        doc.root.children.push(btn);

        let mut history = CommandHistory::new();
        let cmd = Box::new(ChangePropertyCommand::new(
            btn_id,
            "label".into(),
            PropertyValue::String("New".into()),
        ));

        history.execute(cmd, &mut doc);
        assert_eq!(
            doc.root.children[0].properties.get("label"),
            Some(&PropertyValue::String("New".into()))
        );

        history.undo(&mut doc);
        assert_eq!(
            doc.root.children[0].properties.get("label"),
            Some(&PropertyValue::String("Old".into()))
        );
    }

    #[test]
    fn redo_cleared_after_new_command() {
        let mut doc = make_doc();
        let mut history = CommandHistory::new();

        let btn = ComponentNode::new(ComponentType::Button).with_name("btn1");
        history.execute(
            Box::new(AddComponentCommand {
                parent_id: None,
                node: btn,
                index: 0,
            }),
            &mut doc,
        );

        history.undo(&mut doc);
        assert!(history.can_redo());

        let txt = ComponentNode::new(ComponentType::Text).with_name("txt");
        history.execute(
            Box::new(AddComponentCommand {
                parent_id: None,
                node: txt,
                index: 0,
            }),
            &mut doc,
        );

        assert!(!history.can_redo());
    }

    #[test]
    fn move_component_between_parents() {
        let mut doc = make_doc();
        let container = ComponentNode::new(ComponentType::Container).with_name("container");
        let container_id = container.id;
        doc.root.children.push(container);

        let btn = ComponentNode::new(ComponentType::Button).with_name("btn");
        let btn_id = btn.id;
        doc.root.children.push(btn);

        let mut history = CommandHistory::new();
        let cmd = Box::new(MoveComponentCommand::new(btn_id, Some(container_id), 0));

        history.execute(cmd, &mut doc);
        assert_eq!(doc.root.children.len(), 1);
        assert_eq!(doc.root.children[0].children.len(), 1);
        assert_eq!(doc.root.children[0].children[0].name.as_deref(), Some("btn"));

        history.undo(&mut doc);
        assert_eq!(doc.root.children.len(), 2);
        assert_eq!(doc.root.children[0].children.len(), 0);
    }

    #[test]
    fn max_size_evicts_old_commands() {
        let mut doc = make_doc();
        let mut history = CommandHistory::new().with_max_size(3);

        for i in 0..5 {
            let node = ComponentNode::new(ComponentType::Text).with_name(&format!("t{i}"));
            history.execute(
                Box::new(AddComponentCommand {
                    parent_id: None,
                    node,
                    index: 0,
                }),
                &mut doc,
            );
        }

        assert_eq!(history.undo_count(), 3);
    }
}

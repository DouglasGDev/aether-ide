use std::collections::HashSet;

use crate::model::{ComponentId, ComponentNode, DesignDocument};
use crate::properties::PropertyValue;

pub trait Command {
    fn execute(&mut self, doc: &mut DesignDocument);
    fn undo(&mut self, doc: &mut DesignDocument);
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
        let excess = self.undo_stack.len().saturating_sub(max_size);
        self.undo_stack.drain(..excess);
        let excess = self.redo_stack.len().saturating_sub(max_size);
        self.redo_stack.drain(..excess);
        self
    }

    pub fn execute(&mut self, mut cmd: Box<dyn Command>, doc: &mut DesignDocument) {
        cmd.execute(doc);
        self.redo_stack.clear();
        if self.max_size == 0 {
            return;
        }
        self.undo_stack.push(cmd);

        if self.undo_stack.len() > self.max_size {
            self.undo_stack.remove(0);
        }
    }

    pub fn undo(&mut self, doc: &mut DesignDocument) -> bool {
        if let Some(mut cmd) = self.undo_stack.pop() {
            cmd.undo(doc);
            self.redo_stack.push(cmd);
            true
        } else {
            false
        }
    }

    pub fn redo(&mut self, doc: &mut DesignDocument) -> bool {
        if let Some(mut cmd) = self.redo_stack.pop() {
            cmd.execute(doc);
            self.undo_stack.push(cmd);
            if self.undo_stack.len() > self.max_size {
                self.undo_stack.remove(0);
            }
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
    applied: bool,
}

impl AddComponentCommand {
    pub fn new(parent_id: Option<ComponentId>, node: ComponentNode, index: usize) -> Self {
        Self {
            parent_id,
            node,
            index,
            applied: false,
        }
    }
}

impl Command for AddComponentCommand {
    fn execute(&mut self, doc: &mut DesignDocument) {
        self.applied = insert_node(&mut doc.root, self.parent_id, &self.node, self.index);
    }

    fn undo(&mut self, doc: &mut DesignDocument) {
        if self.applied {
            extract_node(&mut doc.root, self.node.id);
            self.applied = false;
        }
    }

    fn description(&self) -> &str {
        "Adicionar componente"
    }
}

/// Num `PageControl`, `selected` guarda a **casa** da folha da frente. Quem tira uma folha ou
/// troca a ordem muda as casas, e sem acompanhar a folha a página aberta trocaria sozinha — na
/// prancheta e, como o número vai para o arquivo, na abertura do app.
struct Frente {
    controle: ComponentId,
    folha: Option<ComponentId>,
    antes: Option<PropertyValue>,
    casa: usize,
}

impl Frente {
    /// `None` quando o componente não é um controle de abas.
    fn anotar(root: &ComponentNode, controle: ComponentId) -> Option<Self> {
        let no = find_node(root, controle)?;
        if !no.component_type.is_page_control() {
            return None;
        }
        let antes = no.properties.get("selected").cloned();
        let pedida = match antes {
            Some(PropertyValue::Number(n)) => n.max(0.0) as usize,
            _ => 0,
        };
        let casa = pedida.min(no.children.len().saturating_sub(1));
        let folha = no.children.get(casa).map(|f| f.id);
        Some(Self {
            controle,
            folha,
            antes,
            casa,
        })
    }

    /// Leva o `selected` para onde a mesma folha foi parar. Se ela saiu do controle, fica a casa,
    /// que passa a mostrar a vizinha.
    fn seguir(&self, root: &mut ComponentNode) {
        let Some(no) = find_node_mut(root, self.controle) else {
            return;
        };
        let nova = no
            .children
            .iter()
            .position(|f| Some(f.id) == self.folha)
            .unwrap_or_else(|| self.casa.min(no.children.len().saturating_sub(1)));
        if nova != self.casa {
            no.properties
                .set("selected", PropertyValue::Number(nova as f64));
        }
    }

    fn devolver(&self, root: &mut ComponentNode) {
        let Some(no) = find_node_mut(root, self.controle) else {
            return;
        };
        match &self.antes {
            Some(valor) => no.properties.set("selected", valor.clone()),
            None => {
                no.properties.remove("selected");
            }
        }
    }
}

pub struct RemoveComponentCommand {
    pub target_id: ComponentId,
    removed: Option<(ComponentNode, ComponentId, usize)>,
    frente: Option<Frente>,
}

impl RemoveComponentCommand {
    pub fn new(target_id: ComponentId) -> Self {
        Self {
            target_id,
            removed: None,
            frente: None,
        }
    }
}

impl Command for RemoveComponentCommand {
    fn execute(&mut self, doc: &mut DesignDocument) {
        self.removed = None;
        self.frente = None;
        if let Some(parent_id) = find_parent_id(&doc.root, self.target_id) {
            let frente = Frente::anotar(&doc.root, parent_id);
            if let Some((node, index)) = extract_node(&mut doc.root, self.target_id) {
                self.removed = Some((node, parent_id, index));
                if let Some(frente) = &frente {
                    frente.seguir(&mut doc.root);
                }
                self.frente = frente;
            }
        }
    }

    fn undo(&mut self, doc: &mut DesignDocument) {
        if let Some((node, parent_id, index)) = &self.removed
            && insert_node(&mut doc.root, Some(*parent_id), node, *index)
        {
            self.removed = None;
            if let Some(frente) = self.frente.take() {
                frente.devolver(&mut doc.root);
            }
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
    original: Option<(ComponentId, usize)>,
    frentes: Vec<Frente>,
}

impl MoveComponentCommand {
    pub fn new(
        target_id: ComponentId,
        new_parent_id: Option<ComponentId>,
        new_index: usize,
    ) -> Self {
        Self {
            target_id,
            new_parent_id,
            new_index,
            original: None,
            frentes: Vec::new(),
        }
    }
}

impl Command for MoveComponentCommand {
    fn execute(&mut self, doc: &mut DesignDocument) {
        // Os dois lados do movimento podem ser controles de abas, e são o mesmo ao reordenar.
        let antigo = find_parent_id(&doc.root, self.target_id);
        let novo = self.new_parent_id.unwrap_or(doc.root.id);
        let mut pais: Vec<ComponentId> = antigo.into_iter().collect();
        if antigo != Some(novo) {
            pais.push(novo);
        }
        let frentes: Vec<Frente> = pais
            .into_iter()
            .filter_map(|pai| Frente::anotar(&doc.root, pai))
            .collect();
        self.original = move_node(
            &mut doc.root,
            self.target_id,
            self.new_parent_id,
            self.new_index,
        );
        self.frentes.clear();
        if self.original.is_some() {
            for frente in &frentes {
                frente.seguir(&mut doc.root);
            }
            self.frentes = frentes;
        }
    }

    fn undo(&mut self, doc: &mut DesignDocument) {
        if let Some((parent_id, index)) = self.original
            && move_node(&mut doc.root, self.target_id, Some(parent_id), index).is_some()
        {
            self.original = None;
            for frente in self.frentes.drain(..) {
                frente.devolver(&mut doc.root);
            }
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
    old_value: Option<Option<PropertyValue>>,
}

impl ChangePropertyCommand {
    pub fn new(target_id: ComponentId, key: String, new_value: PropertyValue) -> Self {
        Self {
            target_id,
            key,
            new_value,
            old_value: None,
        }
    }
}

impl Command for ChangePropertyCommand {
    fn execute(&mut self, doc: &mut DesignDocument) {
        self.old_value = None;
        if let Some(node) = find_node_mut(&mut doc.root, self.target_id) {
            self.old_value = Some(node.properties.remove(&self.key));
            node.properties.set(&self.key, self.new_value.clone());
        }
    }

    fn undo(&mut self, doc: &mut DesignDocument) {
        if let Some(old) = self.old_value.take()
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

pub struct UpdateComponentCommand {
    pub node: ComponentNode,
    previous: Option<ComponentNode>,
}

impl UpdateComponentCommand {
    pub fn new(node: ComponentNode) -> Self {
        Self {
            node,
            previous: None,
        }
    }
}

impl Command for UpdateComponentCommand {
    fn execute(&mut self, doc: &mut DesignDocument) {
        self.previous = None;
        if !valid_subtree(&doc.root, &self.node, Some(self.node.id)) {
            return;
        }
        if let Some(node) = find_node_mut(&mut doc.root, self.node.id) {
            self.previous = Some(std::mem::replace(node, self.node.clone()));
        }
    }

    fn undo(&mut self, doc: &mut DesignDocument) {
        if let Some(previous) = &self.previous
            && valid_subtree(&doc.root, previous, Some(previous.id))
            && let Some(node) = find_node_mut(&mut doc.root, previous.id)
        {
            *node = previous.clone();
            self.previous = None;
        }
    }

    fn description(&self) -> &str {
        "Atualizar componente"
    }
}

pub struct BatchCommand {
    pub updates: Vec<ComponentNode>,
    previous: Vec<Option<ComponentNode>>,
}

impl BatchCommand {
    pub fn new(updates: Vec<ComponentNode>) -> Self {
        Self {
            updates,
            previous: Vec::new(),
        }
    }
}

/// Aplica várias atualizações num único passo de undo/redo (alinhamentos e
/// distribuições tocam vários irmãos de uma vez).
impl Command for BatchCommand {
    fn execute(&mut self, doc: &mut DesignDocument) {
        self.previous = self
            .updates
            .iter()
            .map(|update| {
                if !valid_subtree(&doc.root, update, Some(update.id)) {
                    return None;
                }
                match find_node_mut(&mut doc.root, update.id) {
                    Some(node) => Some(std::mem::replace(node, update.clone())),
                    None => None,
                }
            })
            .collect();
    }

    fn undo(&mut self, doc: &mut DesignDocument) {
        for (update, previous) in self.updates.iter().zip(&self.previous) {
            if let (Some(previous), Some(node)) =
                (previous, find_node_mut(&mut doc.root, update.id))
            {
                *node = previous.clone();
            }
        }
        self.previous.clear();
    }

    fn description(&self) -> &str {
        "Operação em lote"
    }
}

fn find_node(node: &ComponentNode, id: ComponentId) -> Option<&ComponentNode> {
    if node.id == id {
        return Some(node);
    }
    node.children.iter().find_map(|child| find_node(child, id))
}

fn accepts_children(node: &ComponentNode) -> bool {
    node.component_type.accepts_children()
}

/// Além de caber na caixa, o filho tem de ser do tipo que aquela caixa aceita: uma aba solta num
/// container ou um botão dentro de um controle de abas chegariam ao runtime como conteúdo que
/// nenhuma tira mostra.
fn aceita_na_caixa(parent: &ComponentNode, child: &ComponentNode) -> bool {
    parent
        .component_type
        .aceita_como_filho(&child.component_type)
}

fn collect_ids(node: &ComponentNode, ids: &mut HashSet<ComponentId>) -> bool {
    ids.insert(node.id) && node.children.iter().all(|child| collect_ids(child, ids))
}

fn ids_available(
    node: &ComponentNode,
    ids: &HashSet<ComponentId>,
    replaced_id: Option<ComponentId>,
) -> bool {
    if Some(node.id) == replaced_id {
        return true;
    }
    !ids.contains(&node.id)
        && node
            .children
            .iter()
            .all(|child| ids_available(child, ids, replaced_id))
}

fn valid_subtree(
    root: &ComponentNode,
    node: &ComponentNode,
    replaced_id: Option<ComponentId>,
) -> bool {
    let mut ids = HashSet::new();
    collect_ids(node, &mut ids) && ids_available(root, &ids, replaced_id)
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

fn insert_node(
    root: &mut ComponentNode,
    parent_id: Option<ComponentId>,
    node: &ComponentNode,
    index: usize,
) -> bool {
    if !valid_subtree(root, node, None) {
        return false;
    }
    let target = match parent_id {
        Some(id) => find_node_mut(root, id),
        None => Some(root),
    };
    if let Some(parent) = target
        && accepts_children(parent)
        && aceita_na_caixa(parent, node)
    {
        let idx = index.min(parent.children.len());
        parent.children.insert(idx, node.clone());
        return true;
    }
    false
}

fn move_node(
    root: &mut ComponentNode,
    target_id: ComponentId,
    parent_id: Option<ComponentId>,
    index: usize,
) -> Option<(ComponentId, usize)> {
    // Finding the old parent also rules out moving the root.
    let old_parent_id = find_parent_id(root, target_id)?;
    let node = find_node(root, target_id)?;
    let parent = match parent_id {
        Some(id) => find_node(root, id)?,
        None => &*root,
    };
    if !accepts_children(parent)
        || !aceita_na_caixa(parent, node)
        || find_node(node, parent.id).is_some()
        || !valid_subtree(root, node, Some(target_id))
    {
        return None;
    }
    let destination_id = parent.id;
    let (node, old_index) = extract_node(root, target_id)?;
    // The validated destination is outside the extracted subtree, so it still exists.
    let parent = find_node_mut(root, destination_id).expect("validated move destination");
    let index = index.min(parent.children.len());
    parent.children.insert(index, node);
    Some((old_parent_id, old_index))
}

/// Camada de estilo do documento que um instantâneo substitui.
#[derive(Debug, Clone, PartialEq)]
pub enum StyleSnapshot {
    Theme(crate::Theme),
    Styles(crate::StyleSheet),
    Mode(crate::ThemeMode),
}

impl StyleSnapshot {
    fn apply(&self, doc: &mut DesignDocument) {
        match self {
            Self::Theme(theme) => doc.theme = theme.clone(),
            Self::Styles(sheet) => doc.styles = sheet.clone(),
            Self::Mode(mode) => doc.mode = *mode,
        }
    }
}

/// Junta vários comandos num passo único de undo/redo — colar uma seleção com
/// vários componentes desfaz tudo de uma vez, como no Delphi.
pub struct CompositeCommand {
    description: String,
    parts: Vec<Box<dyn Command>>,
}

impl CompositeCommand {
    pub fn new(description: impl Into<String>, parts: Vec<Box<dyn Command>>) -> Self {
        Self {
            description: description.into(),
            parts,
        }
    }
}

impl Command for CompositeCommand {
    fn execute(&mut self, doc: &mut DesignDocument) {
        for part in &mut self.parts {
            part.execute(doc);
        }
    }

    fn undo(&mut self, doc: &mut DesignDocument) {
        for part in self.parts.iter_mut().rev() {
            part.undo(doc);
        }
    }

    fn description(&self) -> &str {
        &self.description
    }
}

/// Troca tema, biblioteca de classes ou modo guardando o valor anterior — é o
/// undo dos editores Ferramentas → Tema… e Biblioteca de estilos…, que mexem no
/// documento inteiro em vez de um componente.
pub struct UpdateStyleDocCommand {
    antes: StyleSnapshot,
    depois: StyleSnapshot,
    descricao: String,
}

impl UpdateStyleDocCommand {
    pub fn new(antes: StyleSnapshot, depois: StyleSnapshot, descricao: impl Into<String>) -> Self {
        Self {
            antes,
            depois,
            descricao: descricao.into(),
        }
    }
}

impl Command for UpdateStyleDocCommand {
    fn execute(&mut self, doc: &mut DesignDocument) {
        self.depois.apply(doc);
    }

    fn undo(&mut self, doc: &mut DesignDocument) {
        self.antes.apply(doc);
    }

    fn description(&self) -> &str {
        &self.descricao
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::*;

    fn make_doc() -> DesignDocument {
        DesignDocument::new("Test")
    }

    fn assert_redo_undo_cycles(
        history: &mut CommandHistory,
        doc: &mut DesignDocument,
        before: &str,
        after: &str,
    ) {
        for _ in 0..4 {
            assert!(history.redo(doc));
            assert_eq!(doc.to_ron().unwrap(), after);
            assert!(history.undo(doc));
            assert_eq!(doc.to_ron().unwrap(), before);
        }
    }

    #[test]
    fn add_component_and_undo() {
        let mut doc = make_doc();
        let mut history = CommandHistory::new();

        let btn = ComponentNode::new(ComponentType::Button).with_name("btn");
        let cmd = Box::new(AddComponentCommand::new(None, btn, 0));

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

        let before = doc.to_ron().unwrap();
        let mut history = CommandHistory::new();
        let cmd = Box::new(RemoveComponentCommand::new(btn_id));

        history.execute(cmd, &mut doc);
        assert_eq!(doc.root.children.len(), 0);
        let after = doc.to_ron().unwrap();

        assert!(history.undo(&mut doc));
        assert_eq!(doc.root.children.len(), 1);
        assert_eq!(doc.root.children[0].name.as_deref(), Some("btn"));
        assert_eq!(doc.to_ron().unwrap(), before);
        assert_redo_undo_cycles(&mut history, &mut doc, &before, &after);
    }

    #[test]
    fn change_property_and_undo() {
        let mut doc = make_doc();
        let btn = ComponentNode::new(ComponentType::Button)
            .with_name("btn")
            .with_property("label", PropertyValue::String("Old".into()));
        let btn_id = btn.id;
        doc.root.children.push(btn);

        let before = doc.to_ron().unwrap();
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
        let after = doc.to_ron().unwrap();

        assert!(history.undo(&mut doc));
        assert_eq!(
            doc.root.children[0].properties.get("label"),
            Some(&PropertyValue::String("Old".into()))
        );
        assert_eq!(doc.to_ron().unwrap(), before);
        assert_redo_undo_cycles(&mut history, &mut doc, &before, &after);
    }

    #[test]
    fn redo_cleared_after_new_command() {
        let mut doc = make_doc();
        let mut history = CommandHistory::new();

        let btn = ComponentNode::new(ComponentType::Button).with_name("btn1");
        history.execute(Box::new(AddComponentCommand::new(None, btn, 0)), &mut doc);

        history.undo(&mut doc);
        assert!(history.can_redo());

        let txt = ComponentNode::new(ComponentType::Text).with_name("txt");
        history.execute(Box::new(AddComponentCommand::new(None, txt, 0)), &mut doc);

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

        let before = doc.to_ron().unwrap();
        let mut history = CommandHistory::new();
        let cmd = Box::new(MoveComponentCommand::new(btn_id, Some(container_id), 0));

        history.execute(cmd, &mut doc);
        assert_eq!(doc.root.children.len(), 1);
        assert_eq!(doc.root.children[0].children.len(), 1);
        assert_eq!(
            doc.root.children[0].children[0].name.as_deref(),
            Some("btn")
        );
        let after = doc.to_ron().unwrap();

        assert!(history.undo(&mut doc));
        assert_eq!(doc.root.children.len(), 2);
        assert_eq!(doc.root.children[0].children.len(), 0);
        assert_eq!(doc.to_ron().unwrap(), before);
        assert_redo_undo_cycles(&mut history, &mut doc, &before, &after);
    }

    #[test]
    fn remove_nested_subtree_restores_order_over_repeated_cycles() {
        let subtree = ComponentNode::new(ComponentType::Container)
            .with_child(ComponentNode::new(ComponentType::Button).with_name("nested"));
        let target_id = subtree.id;
        let parent = ComponentNode::new(ComponentType::ScrollView)
            .with_child(ComponentNode::new(ComponentType::Text).with_name("first"))
            .with_child(subtree)
            .with_child(ComponentNode::new(ComponentType::Text).with_name("last"));
        let mut doc = make_doc();
        doc.root.children.push(parent);
        let before = doc.to_ron().unwrap();
        let mut history = CommandHistory::new();
        history.execute(Box::new(RemoveComponentCommand::new(target_id)), &mut doc);
        assert_eq!(doc.root.children[0].children.len(), 2);
        let after = doc.to_ron().unwrap();
        assert!(history.undo(&mut doc));
        assert_eq!(doc.to_ron().unwrap(), before);
        assert_redo_undo_cycles(&mut history, &mut doc, &before, &after);
    }

    #[test]
    fn change_previously_absent_property_restores_absence() {
        let mut doc = make_doc();
        let node = ComponentNode::new(ComponentType::Button);
        let target_id = node.id;
        doc.root.children.push(node);
        let before = doc.to_ron().unwrap();
        let mut history = CommandHistory::new();
        history.execute(
            Box::new(ChangePropertyCommand::new(
                target_id,
                "label".into(),
                PropertyValue::String("New".into()),
            )),
            &mut doc,
        );
        assert_eq!(
            doc.root.children[0].properties.get("label"),
            Some(&PropertyValue::String("New".into()))
        );
        let after = doc.to_ron().unwrap();
        assert!(history.undo(&mut doc));
        assert!(doc.root.children[0].properties.get("label").is_none());
        assert_eq!(doc.to_ron().unwrap(), before);
        assert_redo_undo_cycles(&mut history, &mut doc, &before, &after);
    }

    #[test]
    fn update_component_and_root_restore_full_snapshots() {
        let mut original = make_doc();
        let container = ComponentNode::new(ComponentType::Container)
            .with_name("original")
            .with_property("label", PropertyValue::String("Old".into()))
            .with_child(ComponentNode::new(ComponentType::Button).with_name("child"));
        let container_id = container.id;
        original.root.children.push(container);
        original
            .root
            .children
            .push(ComponentNode::new(ComponentType::Text).with_name("sibling"));

        for target_id in [container_id, original.root.id] {
            let mut doc = original.clone();
            let before = doc.to_ron().unwrap();
            let mut updated = find_node(&doc.root, target_id).unwrap().clone();
            updated.name = Some("updated".into());
            updated.component_type = ComponentType::ScrollView;
            updated.visible = false;
            updated.layout.x = 12.0;
            updated.layout.y = 24.0;
            updated.layout.width = crate::properties::Dimension::Px(200.0);
            updated.layout.gap = 8.0;
            updated
                .properties
                .set("label", PropertyValue::String("New".into()));
            updated.children[0].visible = false;
            updated
                .children
                .push(ComponentNode::new(ComponentType::Button).with_name("added"));
            let mut expected = doc.clone();
            *find_node_mut(&mut expected.root, target_id).unwrap() = updated.clone();
            let after = expected.to_ron().unwrap();

            let mut history = CommandHistory::new();
            history.execute(Box::new(UpdateComponentCommand::new(updated)), &mut doc);
            assert_eq!(find_node(&doc.root, target_id).unwrap().id, target_id);
            assert_eq!(doc.to_ron().unwrap(), after);
            assert!(history.undo(&mut doc));
            assert_eq!(doc.to_ron().unwrap(), before);
            assert_redo_undo_cycles(&mut history, &mut doc, &before, &after);
        }
    }

    #[test]
    fn invalid_moves_and_their_undo_redo_leave_document_unchanged() {
        let descendant = ComponentNode::new(ComponentType::ScrollView)
            .with_child(ComponentNode::new(ComponentType::Button).with_name("nested"));
        let descendant_id = descendant.id;
        let container = ComponentNode::new(ComponentType::Container)
            .with_name("target")
            .with_child(descendant);
        let target_id = container.id;
        let leaf = ComponentNode::new(ComponentType::Button).with_name("leaf");
        let leaf_id = leaf.id;
        let mut original = make_doc();
        original.root.children.push(container);
        original.root.children.push(leaf);
        let missing_id = ComponentId(u64::MAX);

        for (target, parent) in [
            (target_id, Some(target_id)),
            (target_id, Some(descendant_id)),
            (target_id, Some(missing_id)),
            (target_id, Some(leaf_id)),
            (original.root.id, Some(descendant_id)),
            (original.root.id, None),
            (missing_id, None),
        ] {
            let mut doc = original.clone();
            let before = doc.to_ron().unwrap();
            let mut history = CommandHistory::new();
            history.execute(
                Box::new(MoveComponentCommand::new(target, parent, 0)),
                &mut doc,
            );
            assert_eq!(doc.to_ron().unwrap(), before);
            assert!(history.undo(&mut doc));
            assert_eq!(doc.to_ron().unwrap(), before);
            assert_redo_undo_cycles(&mut history, &mut doc, &before, &before);
        }
    }

    #[test]
    fn moves_accept_all_container_types_and_restore_sibling_order() {
        for component_type in [
            ComponentType::Container,
            ComponentType::ScrollView,
            ComponentType::ListView,
            ComponentType::GroupBox,
        ] {
            let target = ComponentNode::new(ComponentType::Container)
                .with_child(ComponentNode::new(ComponentType::Button).with_name("nested"));
            let target_id = target.id;
            let destination = ComponentNode::new(component_type)
                .with_child(ComponentNode::new(ComponentType::Text).with_name("first"));
            let destination_id = destination.id;
            let mut doc = make_doc();
            doc.root.children.push(destination);
            doc.root.children.push(target);
            doc.root
                .children
                .push(ComponentNode::new(ComponentType::Text));
            let before = doc.to_ron().unwrap();
            let mut history = CommandHistory::new();
            history.execute(
                Box::new(MoveComponentCommand::new(
                    target_id,
                    Some(destination_id),
                    usize::MAX,
                )),
                &mut doc,
            );
            assert_eq!(doc.root.children[0].children[1].id, target_id);
            assert_eq!(doc.root.children[0].children[1].children.len(), 1);
            let after = doc.to_ron().unwrap();
            assert!(history.undo(&mut doc));
            assert_eq!(doc.to_ron().unwrap(), before);
            assert_redo_undo_cycles(&mut history, &mut doc, &before, &after);
        }
    }

    #[test]
    fn move_within_same_parent_and_to_root_restores_index() {
        let first = ComponentNode::new(ComponentType::Text).with_name("first");
        let target = ComponentNode::new(ComponentType::Button).with_name("target");
        let target_id = target.id;
        let last = ComponentNode::new(ComponentType::Text).with_name("last");
        let parent = ComponentNode::new(ComponentType::Container)
            .with_child(first)
            .with_child(target)
            .with_child(last);
        let parent_id = parent.id;
        let mut original = make_doc();
        original.root.children.push(parent);

        for parent in [Some(parent_id), None] {
            let mut doc = original.clone();
            let before = doc.to_ron().unwrap();
            let mut history = CommandHistory::new();
            history.execute(
                Box::new(MoveComponentCommand::new(target_id, parent, usize::MAX)),
                &mut doc,
            );
            let destination = find_node(&doc.root, parent.unwrap_or(doc.root.id)).unwrap();
            assert_eq!(destination.children.last().unwrap().id, target_id);
            let after = doc.to_ron().unwrap();
            assert!(history.undo(&mut doc));
            assert_eq!(doc.to_ron().unwrap(), before);
            assert_redo_undo_cycles(&mut history, &mut doc, &before, &after);
        }
    }

    #[test]
    fn duplicate_add_and_undo_leave_document_unchanged() {
        let existing = ComponentNode::new(ComponentType::Button).with_name("existing");
        let container = ComponentNode::new(ComponentType::Container).with_child(existing.clone());
        let mut original = make_doc();
        original.root.children.push(container.clone());
        let repeated_child = ComponentNode::new(ComponentType::Text);
        let internally_duplicated = ComponentNode::new(ComponentType::Container)
            .with_child(repeated_child.clone())
            .with_child(repeated_child);

        for node in [
            existing.clone(),
            container,
            original.root.clone(),
            ComponentNode::new(ComponentType::Container).with_child(existing),
            internally_duplicated,
        ] {
            let mut doc = original.clone();
            let before = doc.to_ron().unwrap();
            let mut command = AddComponentCommand::new(None, node.clone(), 0);
            command.execute(&mut doc);
            assert_eq!(doc.to_ron().unwrap(), before);
            command.undo(&mut doc);
            assert_eq!(doc.to_ron().unwrap(), before);

            let mut history = CommandHistory::new();
            history.execute(Box::new(AddComponentCommand::new(None, node, 0)), &mut doc);
            assert_eq!(doc.to_ron().unwrap(), before);
            assert!(history.undo(&mut doc));
            assert_eq!(doc.to_ron().unwrap(), before);
            assert_redo_undo_cycles(&mut history, &mut doc, &before, &before);
        }
    }

    #[test]
    fn add_to_missing_or_leaf_parent_and_undo_are_noops() {
        let mut original = make_doc();
        let leaf = ComponentNode::new(ComponentType::Button);
        let leaf_id = leaf.id;
        original.root.children.push(leaf);
        for parent in [Some(ComponentId(u64::MAX)), Some(leaf_id)] {
            let mut doc = original.clone();
            let before = doc.to_ron().unwrap();
            let node = ComponentNode::new(ComponentType::Text);
            let mut command = AddComponentCommand::new(parent, node.clone(), 0);
            command.execute(&mut doc);
            assert_eq!(doc.to_ron().unwrap(), before);
            command.undo(&mut doc);
            assert_eq!(doc.to_ron().unwrap(), before);

            // A failed add must not claim a node inserted later by another operation.
            doc.root.children.push(node);
            let before_undo = doc.to_ron().unwrap();
            command.undo(&mut doc);
            assert_eq!(doc.to_ron().unwrap(), before_undo);
        }
    }

    #[test]
    fn remove_root_or_missing_node_is_noop() {
        let mut original = make_doc();
        original
            .root
            .children
            .push(ComponentNode::new(ComponentType::Button));
        for target_id in [original.root.id, ComponentId(u64::MAX)] {
            let mut doc = original.clone();
            let before = doc.to_ron().unwrap();
            let mut history = CommandHistory::new();
            history.execute(Box::new(RemoveComponentCommand::new(target_id)), &mut doc);
            assert_eq!(doc.to_ron().unwrap(), before);
            assert!(history.undo(&mut doc));
            assert_eq!(doc.to_ron().unwrap(), before);
            assert_redo_undo_cycles(&mut history, &mut doc, &before, &before);
        }
    }

    #[test]
    fn missing_property_and_update_targets_are_noops() {
        let mut doc = make_doc();
        doc.root
            .children
            .push(ComponentNode::new(ComponentType::Button));
        let before = doc.to_ron().unwrap();
        let missing = ComponentNode::new(ComponentType::Text);
        let commands: Vec<Box<dyn Command>> = vec![
            Box::new(ChangePropertyCommand::new(
                missing.id,
                "label".into(),
                PropertyValue::String("New".into()),
            )),
            Box::new(UpdateComponentCommand::new(missing)),
        ];
        for command in commands {
            let mut history = CommandHistory::new();
            history.execute(command, &mut doc);
            assert_eq!(doc.to_ron().unwrap(), before);
            assert!(history.undo(&mut doc));
            assert_eq!(doc.to_ron().unwrap(), before);
            assert_redo_undo_cycles(&mut history, &mut doc, &before, &before);
        }
    }

    #[test]
    fn update_rejects_duplicate_ids_without_an_undo_snapshot() {
        let existing = ComponentNode::new(ComponentType::Button);
        let target = ComponentNode::new(ComponentType::Container)
            .with_child(ComponentNode::new(ComponentType::Text));
        let mut original = make_doc();
        original.root.children.push(target.clone());
        original.root.children.push(existing.clone());
        let mut external_collision = target.clone();
        external_collision.children.push(existing);
        let mut internal_collision = target;
        internal_collision.children[0].id = internal_collision.id;

        for node in [external_collision, internal_collision] {
            let mut doc = original.clone();
            let before = doc.to_ron().unwrap();
            let mut history = CommandHistory::new();
            history.execute(Box::new(UpdateComponentCommand::new(node)), &mut doc);
            assert_eq!(doc.to_ron().unwrap(), before);
            assert!(history.undo(&mut doc));
            assert_eq!(doc.to_ron().unwrap(), before);
            assert_redo_undo_cycles(&mut history, &mut doc, &before, &before);
        }
    }

    #[test]
    fn failed_move_undo_does_not_extract_current_subtree() {
        let target = ComponentNode::new(ComponentType::Container)
            .with_child(ComponentNode::new(ComponentType::Button));
        let target_id = target.id;
        let source = ComponentNode::new(ComponentType::Container).with_child(target);
        let destination = ComponentNode::new(ComponentType::ListView);
        let destination_id = destination.id;
        let mut doc = make_doc();
        doc.root.children.push(source);
        doc.root.children.push(destination);
        let original = doc.to_ron().unwrap();
        let mut command = MoveComponentCommand::new(target_id, Some(destination_id), 0);
        command.execute(&mut doc);
        let source = doc.root.children.remove(0);
        let before = doc.to_ron().unwrap();
        command.undo(&mut doc);
        assert_eq!(doc.to_ron().unwrap(), before);
        assert!(find_node(&doc.root, target_id).is_some());
        doc.root.children.insert(0, source);
        command.undo(&mut doc);
        assert_eq!(doc.to_ron().unwrap(), original);
    }

    #[test]
    fn failed_remove_undo_preserves_snapshot_and_existing_data() {
        let target = ComponentNode::new(ComponentType::Button);
        let target_id = target.id;
        let parent = ComponentNode::new(ComponentType::Container).with_child(target);
        let mut doc = make_doc();
        doc.root.children.push(parent);
        let original = doc.to_ron().unwrap();
        let mut command = RemoveComponentCommand::new(target_id);
        command.execute(&mut doc);
        let parent = doc.root.children.remove(0);
        let before = doc.to_ron().unwrap();
        command.undo(&mut doc);
        assert_eq!(doc.to_ron().unwrap(), before);
        doc.root.children.push(parent);
        command.undo(&mut doc);
        assert_eq!(doc.to_ron().unwrap(), original);
    }

    #[test]
    fn failed_reexecution_clears_previous_undo_state() {
        let target = ComponentNode::new(ComponentType::Button)
            .with_property("label", PropertyValue::String("Original".into()));
        let target_id = target.id;
        let mut doc = make_doc();
        doc.root.children.push(target.clone());
        let mut property = ChangePropertyCommand::new(
            target_id,
            "label".into(),
            PropertyValue::String("New".into()),
        );
        property.execute(&mut doc);
        doc.root.children.clear();
        property.execute(&mut doc);
        doc.root.children.push(target.clone());
        let before = doc.to_ron().unwrap();
        property.undo(&mut doc);
        assert_eq!(doc.to_ron().unwrap(), before);

        let mut updated = target.clone();
        updated.name = Some("updated".into());
        let mut update = UpdateComponentCommand::new(updated);
        update.execute(&mut doc);
        doc.root.children.clear();
        update.execute(&mut doc);
        let mut replacement = target;
        replacement.name = Some("replacement".into());
        doc.root.children.push(replacement);
        let before = doc.to_ron().unwrap();
        update.undo(&mut doc);
        assert_eq!(doc.to_ron().unwrap(), before);

        let mut remove = RemoveComponentCommand::new(target_id);
        remove.execute(&mut doc);
        remove.execute(&mut doc);
        let before = doc.to_ron().unwrap();
        remove.undo(&mut doc);
        assert_eq!(doc.to_ron().unwrap(), before);

        let target = ComponentNode::new(ComponentType::Button);
        let target_id = target.id;
        doc.root.children.push(target);
        let destination = ComponentNode::new(ComponentType::Container);
        let destination_id = destination.id;
        doc.root.children.push(destination);
        let mut movement = MoveComponentCommand::new(target_id, Some(destination_id), 0);
        movement.execute(&mut doc);
        movement.new_parent_id = Some(ComponentId(u64::MAX));
        movement.execute(&mut doc);
        let before = doc.to_ron().unwrap();
        movement.undo(&mut doc);
        assert_eq!(doc.to_ron().unwrap(), before);

        let node = ComponentNode::new(ComponentType::Text);
        let mut add = AddComponentCommand::new(None, node, 0);
        add.execute(&mut doc);
        add.execute(&mut doc);
        let before = doc.to_ron().unwrap();
        add.undo(&mut doc);
        assert_eq!(doc.to_ron().unwrap(), before);
    }

    #[test]
    fn zero_capacity_history_executes_without_retaining_commands() {
        let mut doc = make_doc();
        let mut history = CommandHistory::new().with_max_size(0);
        history.execute(
            Box::new(AddComponentCommand::new(
                None,
                ComponentNode::new(ComponentType::Button),
                0,
            )),
            &mut doc,
        );
        assert_eq!(doc.root.children.len(), 1);
        assert_eq!(history.undo_count(), 0);
        assert_eq!(history.redo_count(), 0);
        assert!(!history.can_undo());
        assert!(!history.can_redo());
        assert!(!history.undo(&mut doc));
        assert!(!history.redo(&mut doc));
        assert_eq!(doc.root.children.len(), 1);
    }

    #[test]
    fn reducing_history_capacity_trims_existing_undo_and_redo() {
        let mut doc = make_doc();
        let mut history = CommandHistory::new();
        for _ in 0..4 {
            history.execute(
                Box::new(AddComponentCommand::new(
                    None,
                    ComponentNode::new(ComponentType::Button),
                    0,
                )),
                &mut doc,
            );
        }
        assert!(history.undo(&mut doc));
        assert!(history.undo(&mut doc));
        history = history.with_max_size(1);
        assert_eq!(history.undo_count(), 1);
        assert_eq!(history.redo_count(), 1);
        assert!(history.redo(&mut doc));
        assert!(history.undo_count() <= 1);
        history = history.with_max_size(0);
        assert!(!history.can_undo());
        assert!(!history.can_redo());
        assert!(!history.undo(&mut doc));
        assert!(!history.redo(&mut doc));
    }

    #[test]
    fn batch_command_applies_all_updates_and_restores_in_one_undo() {
        let mut doc = make_doc();
        let first = ComponentNode::new(ComponentType::Button).with_name("first");
        let second = ComponentNode::new(ComponentType::Button).with_name("second");
        let (first_id, second_id) = (first.id, second.id);
        doc.root.children.push(first);
        doc.root.children.push(second);
        let before = doc.to_ron().unwrap();

        let mut updated_first = doc.root.find(first_id).unwrap().clone();
        updated_first.layout.x = 64.0;
        let mut updated_second = doc.root.find(second_id).unwrap().clone();
        updated_second.layout.x = 128.0;
        let mut history = CommandHistory::new();
        history.execute(
            Box::new(BatchCommand::new(vec![updated_first, updated_second])),
            &mut doc,
        );
        assert_eq!(doc.root.find(first_id).unwrap().layout.x, 64.0);
        assert_eq!(doc.root.find(second_id).unwrap().layout.x, 128.0);
        assert_eq!(history.undo_count(), 1);
        assert!(history.undo(&mut doc));
        assert_eq!(doc.to_ron().unwrap(), before);
        assert!(history.redo(&mut doc));
        assert_eq!(doc.root.find(first_id).unwrap().layout.x, 64.0);
        assert_eq!(doc.root.find(second_id).unwrap().layout.x, 128.0);
    }

    #[test]
    fn batch_command_skips_missing_nodes_without_breaking_the_others() {
        let mut doc = make_doc();
        let existing = ComponentNode::new(ComponentType::Button);
        let existing_id = existing.id;
        doc.root.children.push(existing);
        let missing = ComponentNode::new(ComponentType::Text);
        let mut updated = doc.root.find(existing_id).unwrap().clone();
        updated.layout.x = 48.0;
        let mut history = CommandHistory::new();
        history.execute(
            Box::new(BatchCommand::new(vec![updated, missing])),
            &mut doc,
        );
        assert_eq!(doc.root.find(existing_id).unwrap().layout.x, 48.0);
        assert!(history.undo(&mut doc));
        assert_eq!(doc.root.find(existing_id).unwrap().layout.x, 0.0);
    }

    #[test]
    fn update_style_doc_desfaz_tema_classes_e_modo() {
        let mut doc = make_doc();
        let mut history = CommandHistory::new();
        let antes = StyleSnapshot::Theme(doc.theme.clone());
        doc.theme.set_radius("lg", 20.0);
        history.execute(
            Box::new(UpdateStyleDocCommand::new(
                antes,
                StyleSnapshot::Theme(doc.theme.clone()),
                "token de raio",
            )),
            &mut doc,
        );
        assert_eq!(doc.theme.radii.get("lg"), Some(&20.0));
        assert!(history.undo(&mut doc));
        assert!(!doc.theme.radii.contains_key("lg"));
        assert!(history.redo(&mut doc));
        assert_eq!(doc.theme.radii.get("lg"), Some(&20.0));

        let antes = StyleSnapshot::Styles(doc.styles.clone());
        doc.styles.define("cartao", &["card"]);
        history.execute(
            Box::new(UpdateStyleDocCommand::new(
                antes,
                StyleSnapshot::Styles(doc.styles.clone()),
                "classe cartao",
            )),
            &mut doc,
        );
        assert!(doc.styles.get("cartao").is_some());
        assert!(history.undo(&mut doc));
        assert!(doc.styles.get("cartao").is_none());

        let antes = StyleSnapshot::Mode(doc.mode);
        history.execute(
            Box::new(UpdateStyleDocCommand::new(
                antes,
                StyleSnapshot::Mode(crate::ThemeMode::Dark),
                "modo",
            )),
            &mut doc,
        );
        assert_eq!(doc.mode, crate::ThemeMode::Dark);
        assert!(history.undo(&mut doc));
        assert_eq!(doc.mode, crate::ThemeMode::Light);
        assert_eq!(doc.theme.radii.get("lg"), Some(&20.0));
        assert_eq!(history.undo_count(), 1);
    }

    /// Três folhas, a do meio aberta.
    fn doc_com_tres_folhas() -> (DesignDocument, ComponentId, Vec<ComponentId>) {
        let mut doc = make_doc();
        let mut controle = ComponentNode::new(ComponentType::PageControl);
        controle
            .properties
            .set("selected", PropertyValue::Number(1.0));
        for _ in 0..3 {
            controle
                .children
                .push(ComponentNode::new(ComponentType::TabPage));
        }
        let casa = controle.id;
        let folhas = controle.children.iter().map(|f| f.id).collect();
        doc.root.children.push(controle);
        (doc, casa, folhas)
    }

    fn folha_na_frente(doc: &DesignDocument, casa: ComponentId) -> ComponentId {
        let no = doc.root.find(casa).unwrap();
        let Some(PropertyValue::Number(n)) = no.properties.get("selected") else {
            return no.children[0].id;
        };
        no.children[*n as usize].id
    }

    #[test]
    fn mexer_em_outra_folha_nao_troca_a_pagina_aberta() {
        let (mut doc, casa, folhas) = doc_com_tres_folhas();
        let aberta = folhas[1];
        let original = doc.to_ron().unwrap();
        let comandos: [Box<dyn Command>; 3] = [
            // A primeira passa para o fim e a última para o começo, por cima da aberta.
            Box::new(MoveComponentCommand::new(folhas[0], Some(casa), 2)),
            Box::new(MoveComponentCommand::new(folhas[2], Some(casa), 0)),
            Box::new(RemoveComponentCommand::new(folhas[0])),
        ];
        for comando in comandos {
            let mut history = CommandHistory::new();
            history.execute(comando, &mut doc);
            assert_eq!(folha_na_frente(&doc, casa), aberta);
            history.undo(&mut doc);
            assert_eq!(doc.to_ron().unwrap(), original, "o desfazer devolve tudo");
        }
    }

    #[test]
    fn tirar_a_folha_aberta_mostra_a_vizinha() {
        let (mut doc, casa, folhas) = doc_com_tres_folhas();
        let mut history = CommandHistory::new();
        history.execute(Box::new(RemoveComponentCommand::new(folhas[1])), &mut doc);
        assert_eq!(folha_na_frente(&doc, casa), folhas[2]);
        history.execute(Box::new(RemoveComponentCommand::new(folhas[2])), &mut doc);
        assert_eq!(folha_na_frente(&doc, casa), folhas[0]);
    }

    #[test]
    fn max_size_evicts_old_commands() {
        let mut doc = make_doc();
        let mut history = CommandHistory::new().with_max_size(3);

        for i in 0..5 {
            let node = ComponentNode::new(ComponentType::Text).with_name(&format!("t{i}"));
            history.execute(Box::new(AddComponentCommand::new(None, node, 0)), &mut doc);
        }

        assert_eq!(history.undo_count(), 3);
    }

    /// Página de abas é um par, e o par errado morre na porta: o arrasto que tentasse soltar um
    /// botão dentro do controle, ou uma folha fora dele, deixaria conteúdo que nenhuma tira mostra.
    #[test]
    fn o_historico_so_deixa_a_folha_entrar_no_controle_de_abas() {
        let mut doc = make_doc();
        let controle = ComponentNode::new(ComponentType::PageControl);
        let casa = controle.id;
        doc.root.children.push(controle);
        let mut history = CommandHistory::new();
        let vazio = doc.to_ron().unwrap();
        let botao = ComponentNode::new(ComponentType::Button);
        let aba = ComponentNode::new(ComponentType::TabPage);
        history.execute(
            Box::new(AddComponentCommand::new(Some(casa), botao.clone(), 0)),
            &mut doc,
        );
        assert!(
            doc.root.find(casa).unwrap().children.is_empty(),
            "peça solta não entra numa página de abas"
        );
        assert_eq!(doc.to_ron().unwrap(), vazio, "a recusa não escreveu nada");
        history.execute(
            Box::new(AddComponentCommand::new(Some(casa), aba.clone(), 0)),
            &mut doc,
        );
        assert_eq!(
            doc.root.find(casa).unwrap().children.len(),
            1,
            "a folha é o que cabe no controle"
        );
        let com_folha = doc.to_ron().unwrap();
        history.execute(
            Box::new(AddComponentCommand::new(None, aba.clone(), 0)),
            &mut doc,
        );
        assert!(
            doc.root
                .children
                .iter()
                .all(|n| n.component_type != ComponentType::TabPage),
            "aba solta na raiz não tem tira que a mostre"
        );
        assert_eq!(doc.to_ron().unwrap(), com_folha, "idem fora do controle");
        // Mover é a outra metade do arrasto: o botão da raiz não entra no controle e a folha que já
        // está na tira não migra para o form.
        let dentro = doc.root.find(casa).unwrap().children[0].id;
        let solto = ComponentNode::new(ComponentType::Button);
        doc.root.children.push(solto.clone());
        history.execute(
            Box::new(MoveComponentCommand::new(solto.id, Some(casa), 0)),
            &mut doc,
        );
        assert_eq!(
            doc.root.find(casa).unwrap().children.len(),
            1,
            "mover para dentro do controle obedece a mesma regra"
        );
        history.execute(
            Box::new(MoveComponentCommand::new(dentro, None, 0)),
            &mut doc,
        );
        assert_eq!(
            doc.root.find(casa).unwrap().children.len(),
            1,
            "a folha não sai da tira para o form"
        );
        assert!(
            doc.root
                .children
                .iter()
                .any(|n| n.component_type == ComponentType::Button),
            "o botão que não coube ficou onde estava"
        );
    }
}

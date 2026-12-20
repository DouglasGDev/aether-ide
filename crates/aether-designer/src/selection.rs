use aether_core::ComponentId;

/// Seleção múltipla no estilo Delphi: o último id é o componente principal
/// (mostra handles de resize e é o alvo do inspector).
#[derive(Default)]
pub struct Selection {
    selected: Vec<ComponentId>,
}

impl Selection {
    pub fn new() -> Self {
        Self::default()
    }

    /// Seleciona apenas este componente (comportamento do clique simples).
    pub fn select(&mut self, id: ComponentId) {
        self.selected.clear();
        self.selected.push(id);
    }

    /// Adiciona ou remove da seleção mantendo a ordem (Ctrl+clique).
    pub fn toggle(&mut self, id: ComponentId) {
        if let Some(position) = self.selected.iter().position(|selected| *selected == id) {
            self.selected.remove(position);
        } else {
            self.selected.push(id);
        }
    }

    pub fn deselect(&mut self) {
        self.selected.clear();
    }

    pub fn is_selected(&self, id: ComponentId) -> bool {
        self.selected.contains(&id)
    }

    pub fn has_selection(&self) -> bool {
        !self.selected.is_empty()
    }

    /// Componente principal: o último selecionado.
    pub fn primary(&self) -> Option<ComponentId> {
        self.selected.last().copied()
    }

    pub fn ids(&self) -> &[ComponentId] {
        &self.selected
    }

    pub fn count(&self) -> usize {
        self.selected.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn select_replaces_and_toggle_accumulates_with_primary_last() {
        let mut selection = Selection::new();
        let (a, b, c) = (ComponentId(1), ComponentId(2), ComponentId(3));
        selection.select(a);
        selection.select(b);
        assert_eq!(selection.ids(), &[b]);
        selection.toggle(a);
        selection.toggle(c);
        assert_eq!(selection.ids(), &[b, a, c]);
        assert_eq!(selection.primary(), Some(c));
        selection.toggle(a);
        assert_eq!(selection.ids(), &[b, c]);
        selection.deselect();
        assert!(!selection.has_selection());
        assert_eq!(selection.primary(), None);
    }
}

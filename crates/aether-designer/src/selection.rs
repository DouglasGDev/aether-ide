use aether_core::ComponentId;

pub struct Selection {
    pub selected_id: Option<ComponentId>,
}

impl Selection {
    pub fn new() -> Self {
        Self { selected_id: None }
    }

    pub fn select(&mut self, id: ComponentId) {
        self.selected_id = Some(id);
    }

    pub fn deselect(&mut self) {
        self.selected_id = None;
    }

    pub fn is_selected(&self, id: ComponentId) -> bool {
        self.selected_id == Some(id)
    }

    pub fn has_selection(&self) -> bool {
        self.selected_id.is_some()
    }
}

impl Default for Selection {
    fn default() -> Self {
        Self::new()
    }
}

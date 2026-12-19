use serde::{Deserialize, Serialize};

use crate::events::EventBinding;
use crate::layout::LayoutConstraints;
use crate::properties::{PropertyMap, PropertyValue};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ComponentId(pub u64);

impl ComponentId {
    fn next() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static COUNTER: AtomicU64 = AtomicU64::new(1);
        Self(COUNTER.fetch_add(1, Ordering::Relaxed))
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DesignDocument {
    pub version: u32,
    pub name: String,
    pub root: ComponentNode,
    pub event_bindings: Vec<EventBinding>,
    pub metadata: DocumentMetadata,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DocumentMetadata {
    pub target_width: f32,
    pub target_height: f32,
    pub target_platform: TargetPlatform,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize)]
pub enum TargetPlatform {
    Android,
    IOS,
    Both,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ComponentNode {
    pub id: ComponentId,
    pub name: Option<String>,
    pub component_type: ComponentType,
    pub properties: PropertyMap,
    pub layout: LayoutConstraints,
    pub children: Vec<ComponentNode>,
    pub events: Vec<EventBinding>,
    pub visible: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub enum ComponentType {
    Container,
    Text,
    Button,
    TextInput,
    Image,
    ScrollView,
    ListView,
    Switch,
    Slider,
    ProgressBar,
    Custom(String),
}

impl ComponentNode {
    pub fn new(component_type: ComponentType) -> Self {
        Self {
            id: ComponentId::next(),
            name: None,
            component_type,
            properties: PropertyMap::new(),
            layout: LayoutConstraints::default(),
            children: Vec::new(),
            events: Vec::new(),
            visible: true,
        }
    }

    pub fn with_name(mut self, name: &str) -> Self {
        self.name = Some(name.to_string());
        self
    }

    pub fn with_property(mut self, key: &str, value: PropertyValue) -> Self {
        self.properties.set(key, value);
        self
    }

    pub fn with_child(mut self, child: ComponentNode) -> Self {
        self.children.push(child);
        self
    }
}

impl DesignDocument {
    pub fn new(name: &str) -> Self {
        Self {
            version: 1,
            name: name.to_string(),
            root: ComponentNode::new(ComponentType::Container),
            event_bindings: Vec::new(),
            metadata: DocumentMetadata {
                target_width: 360.0,
                target_height: 640.0,
                target_platform: TargetPlatform::Both,
            },
        }
    }

    pub fn with_root(mut self, root: ComponentNode) -> Self {
        self.root = root;
        self
    }

    pub fn to_ron(&self) -> Result<String, ron::Error> {
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default())
    }

    pub fn from_ron(s: &str) -> Result<Self, ron::error::SpannedError> {
        ron::from_str(s)
    }
}

impl Default for DesignDocument {
    fn default() -> Self {
        Self::new("Untitled")
    }
}

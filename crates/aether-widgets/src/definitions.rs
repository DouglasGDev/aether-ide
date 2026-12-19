// Widget definitions — shared between designer (preview) and runtime (render).
// Phase 1: component type metadata, default properties, supported events.

use aether_core::ComponentType;

pub struct WidgetDef {
    pub component_type: ComponentType,
    pub display_name: &'static str,
    pub category: &'static str,
    pub default_properties: &'static [(&'static str, &'static str)],
}

pub fn all_widget_defs() -> Vec<WidgetDef> {
    vec![
        WidgetDef {
            component_type: ComponentType::Container,
            display_name: "Container",
            category: "Layout",
            default_properties: &[("background", "#FFFFFF")],
        },
        WidgetDef {
            component_type: ComponentType::Text,
            display_name: "Text",
            category: "Basic",
            default_properties: &[("text", "Label"), ("font_size", "16")],
        },
        WidgetDef {
            component_type: ComponentType::Button,
            display_name: "Button",
            category: "Basic",
            default_properties: &[("label", "Button"), ("enabled", "true")],
        },
        WidgetDef {
            component_type: ComponentType::TextInput,
            display_name: "Text Input",
            category: "Input",
            default_properties: &[("placeholder", ""), ("text", "")],
        },
        WidgetDef {
            component_type: ComponentType::Image,
            display_name: "Image",
            category: "Basic",
            default_properties: &[("src", ""), ("fit", "contain")],
        },
        WidgetDef {
            component_type: ComponentType::ScrollView,
            display_name: "Scroll View",
            category: "Layout",
            default_properties: &[],
        },
        WidgetDef {
            component_type: ComponentType::ListView,
            display_name: "List View",
            category: "Layout",
            default_properties: &[],
        },
        WidgetDef {
            component_type: ComponentType::Switch,
            display_name: "Switch",
            category: "Input",
            default_properties: &[("value", "false")],
        },
        WidgetDef {
            component_type: ComponentType::Slider,
            display_name: "Slider",
            category: "Input",
            default_properties: &[("value", "0"), ("min", "0"), ("max", "100")],
        },
        WidgetDef {
            component_type: ComponentType::ProgressBar,
            display_name: "Progress Bar",
            category: "Basic",
            default_properties: &[("value", "0"), ("max", "100")],
        },
    ]
}

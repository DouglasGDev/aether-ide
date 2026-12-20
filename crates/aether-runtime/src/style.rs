//! Ponte entre o sistema de estilo do core e a tela desenhada: guarda os tokens
//! do documento e resolve a cascata de cada widget uma vez na abertura da tela.
//! O frame consulta só o estado visual necessário (base/hover/pressionado/foco/
//! desabilitado), então não há trabalho de cascata por quadro.

use aether_core::{StyleResolver, StyleSheet, Theme, ThemeMode};

use crate::widget::Widget;

/// Tema + biblioteca de classes do documento, exatamente como o IDE exporta.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct StyleContext {
    pub theme: Theme,
    pub styles: StyleSheet,
    pub mode: ThemeMode,
}

impl StyleContext {
    pub fn new(theme: Theme, styles: StyleSheet, mode: ThemeMode) -> Self {
        Self {
            theme,
            styles,
            mode,
        }
    }

    pub fn resolver(&self) -> StyleResolver<'_> {
        StyleResolver::new(&self.theme, &self.styles, self.mode)
    }

    /// Aplica a cascata na árvore inteira.
    pub fn resolve(&self, root: &mut Widget) {
        let resolver = self.resolver();
        resolve_widget(&resolver, root);
    }
}

fn resolve_widget(resolver: &StyleResolver, widget: &mut Widget) {
    let component_type = widget.kind.component_type();
    widget.style = resolver
        .resolve_style(&component_type, &widget.classes, &widget.props.inline)
        .state;
    for child in &mut widget.children {
        resolve_widget(resolver, child);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widget::Widget;
    use aether_core::Color;

    #[test]
    fn contexto_padrao_da_biblioteca() {
        let ctx = StyleContext::default();
        let mut w = Widget::container("C");
        ctx.resolve(&mut w);
        assert_eq!(w.base_style().background, Color::rgb(1.0, 1.0, 1.0));
        assert_eq!(w.base_style().font_size, 16.0);
    }

    #[test]
    fn classe_aplica_raio_sombra_e_variante_de_hover() {
        let ctx = StyleContext::default();
        let mut w = Widget::button("B").classes(&[
            "rounded-full",
            "bg-blue-600",
            "shadow-md",
            "hover:bg-blue-700",
        ]);
        ctx.resolve(&mut w);
        assert!(w.base_style().radius > 100.0);
        assert!(w.base_style().shadow.blur > 0.0);
        assert_ne!(w.style.hover.background, w.style.base.background);
        let hovered = w.style_for(false, false, true, false).background;
        assert_eq!(hovered, w.style.hover.background);
    }

    #[test]
    fn filho_herda_a_resolucao_do_pai_na_arvore() {
        let ctx = StyleContext::default();
        let mut root = Widget::container("R").children(vec![Widget::button("B").classes(&["p-6"])]);
        ctx.resolve(&mut root);
        let child = root.find("B").expect("filho presente");
        assert!(child.base_style().padding.left > 20.0);
    }

    #[test]
    fn propriedade_inline_vence_a_classe() {
        let ctx = StyleContext::default();
        let mut w = Widget::button("B")
            .classes(&["bg-red-500"])
            .background(Color::rgb(0.0, 0.5, 0.0));
        ctx.resolve(&mut w);
        assert_eq!(w.base_style().background, Color::rgb(0.0, 0.5, 0.0));
    }

    #[test]
    fn token_de_tema_muda_o_bloco_sem_classe() {
        let mut theme = Theme::default();
        theme.set_color("primary", Color::rgb(0.1, 0.2, 0.3));
        let ctx = StyleContext::new(theme, StyleSheet::default(), ThemeMode::Light);
        let mut w = Widget::button("B");
        ctx.resolve(&mut w);
        assert_eq!(w.base_style().background, Color::rgb(0.1, 0.2, 0.3));
    }
}

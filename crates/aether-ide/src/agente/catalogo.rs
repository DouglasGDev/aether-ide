//! O que existe para desenhar, dito uma vez: tipos, propriedades, eventos, classes e temas.

use std::fmt::Write as _;

use aether_core::{supported_events_for, temas_prontos};
use aether_widgets::all_widget_defs;

use super::peca::{campo_do_texto, chave};

pub(super) fn texto() -> String {
    let mut out = String::from("Componentes (tipo, tamanho, texto, propriedades, eventos):\n");
    for def in all_widget_defs() {
        let no = def.create_node();
        let tipo = chave(&def.component_type);
        let _ = write!(
            out,
            "  {tipo} «{}» {}x{}",
            def.display_name, def.default_size.0, def.default_size.1
        );
        if campo_do_texto(&def.component_type).is_some() {
            out.push_str(" · texto");
        }
        let mut propriedades: Vec<&String> = no.properties.iter().map(|(nome, _)| nome).collect();
        propriedades.sort();
        if !propriedades.is_empty() {
            let nomes: Vec<&str> = propriedades.iter().map(|nome| nome.as_str()).collect();
            let _ = write!(out, " · {}", nomes.join(", "));
        }
        if def.component_type.accepts_children() {
            out.push_str(" · recebe filhos");
        }
        let eventos = supported_events_for(&tipo);
        if !eventos.is_empty() {
            let _ = write!(out, " · {}", eventos.join(", "));
        }
        out.push('\n');
    }
    out.push_str(
        "Em todos: background e foreground (cor #rrggbb), font_size. \"items\" aceita uma lista. \
         PageControl só recebe TabPage.\n",
    );
    let presets = aether_core::class_names(&aether_core::StyleSheet::default());
    let _ = writeln!(out, "Classes prontas: {}", presets.join(", "));
    out.push_str(
        "Classes utilitárias, como no Tailwind: bg-primary, bg-surface, text-primary, text-muted, \
         text-sm, text-xl, font-bold, rounded-lg, border, border-border, shadow-md, p-4, px-4, \
         opacity-50; com variante: hover:bg-surface, pressed:, focus:, disabled:, dark:.\n",
    );
    let temas: Vec<&str> = temas_prontos().iter().map(|tema| tema.nome).collect();
    let _ = writeln!(out, "Temas: {}", temas.join(", "));
    out
}

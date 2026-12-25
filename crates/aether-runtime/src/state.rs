#[derive(Debug, Clone, Default, PartialEq)]
pub struct ComponentState {
    pub text: String,
    pub checked: bool,
    pub value: f64,
    pub selected: usize,
    /// O arquivo que um componente Imagem mostra; vazio é sem foto.
    pub image: String,
}

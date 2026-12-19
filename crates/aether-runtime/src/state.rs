#[derive(Debug, Clone, Default, PartialEq)]
pub struct ComponentState {
    pub text: String,
    pub checked: bool,
    pub value: f64,
    pub selected: usize,
}

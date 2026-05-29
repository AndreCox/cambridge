pub mod main_view;
pub mod settings_view;
pub mod help_view;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    Main,
    Settings,
    Help,
}

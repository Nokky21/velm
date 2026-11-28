use ratatui::layout::Rect;

pub(crate) const ONBOARDING_TITLE: &str = "  velm";
pub(crate) const ONBOARDING_SUBTITLE: &str =
    "  terminal visual y 100% local · paneles, agentes y suite term-*";
pub(crate) const ONBOARDING_DESCRIPTION: [&str; 3] = [
    "  usa el ratón o el teclado para moverte sin esfuerzo.",
    "  en la barra lateral tienes tus espacios y accesos rápidos a",
    "  repos git, tokens de claude, sql seguro e ia local.",
];
pub(crate) const ONBOARDING_PREFIX_SUFFIX: &str = " modo prefijo · ";
pub(crate) const ONBOARDING_HELP_LABEL: &str = "?";
pub(crate) const ONBOARDING_HELP_SUFFIX: &str = " atajos, temas e ia local";
pub(crate) const ONBOARDING_NEXT: &str =
    "  siguiente: configura agentes (antigravity, claude) e ia local";

pub(crate) fn onboarding_welcome_continue_rect(area: Rect) -> Rect {
    super::widgets::continue_button_rect(area)
}

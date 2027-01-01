use crate::config::profile::Profile;
use crate::manager::components::hotkey_settings::HotkeySettingsState;
use eframe::egui;

use super::CharactersState;

pub fn render_character_editor_column(
    ui: &mut egui::Ui,
    profile: &mut Profile,
    _state: &mut CharactersState,
    _hotkey_state: &mut HotkeySettingsState,
    changed: &mut bool,
) {
    ui.group(|ui| {
        ui.set_min_width(ui.available_width());
        ui.heading("Client Manager");
        ui.label(
            egui::RichText::new(
                "Every client you have set up. Add and edit them on the Sources tab.",
            )
            .weak()
            .small(),
        );
        egui::ScrollArea::vertical()
            .id_salt("client_list_scroll")
            .show(ui, |ui| {
                let mut remove = None;
                for (idx, rule) in profile.custom_windows.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(&rule.alias);
                        if let Some(binding) = &rule.hotkey {
                            ui.label(format!("[{}]", binding.display_name()));
                        }
                        if rule.broadcast {
                            ui.label(egui::RichText::new("broadcast").weak().small());
                        }
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if ui
                                .small_button("🗑")
                                .on_hover_text("Remove Client")
                                .clicked()
                            {
                                remove = Some(idx);
                            }
                        });
                    });
                }
                if let Some(idx) = remove {
                    *changed |= profile.remove_custom_source_rule(idx);
                }
                if profile.custom_windows.is_empty() {
                    ui.label(
                        egui::RichText::new("No clients set up yet.")
                            .weak()
                            .italics(),
                    );
                }
            });
    });
}

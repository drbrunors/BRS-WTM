//! About tab: product, project maintainer and official links.

use eframe::egui::{self, RichText, Ui};

pub const REPO: &str = wtm_core::project::PUBLIC_REPOSITORY;

const HIGHLIGHTS: [(&str, &str); 6] = [
    (
        "Inventory",
        "One line per PC: hostname, user, Windows, CPU, RAM, disk, serial, network, antivirus and activation.",
    ),
    (
        "SFC and DISM",
        "System File Checker and DISM RestoreHealth, with progress, confirmation and a log line.",
    ),
    (
        "Health report",
        "Disk space, SMART, Defender, activation, uptime, pending reboot and memory, with a 0-100 score.",
    ),
    (
        "Printers",
        "Driver, port, status, queued jobs, test page and TCP 9100 for network printers.",
    ),
    (
        "Network test",
        "Ping to the gateway, DNS, public resolvers and the store hosts you add, plus name resolution.",
    ),
    (
        "Tray",
        "The mark stays in the notification area, with load colours in teal, yellow and coral.",
    ),
];

/// Decorative signal traces live in their own gutter, clear of translated text.
fn signal(ui: &Ui, rect: egui::Rect) {
    let painter = ui.painter_at(rect);
    let accent = crate::theme::accent_text(ui);
    let secondary = crate::theme::memory();
    for row in 0..9 {
        for col in 0..24 {
            let at = rect.lerp_inside(egui::vec2(col as f32 / 24.0, row as f32 / 8.0));
            painter.circle_filled(at, 1.0, ui.visuals().text_color().gamma_multiply(0.13));
        }
    }
    for i in 0..16 {
        let t = i as f32 / 15.0;
        let points = (0..=96)
            .map(|j| {
                let x = j as f32 / 96.0;
                let y = 0.5
                    + (x * 9.0 - t * 2.4).sin() * 0.18
                    + (x * 15.0 + t * 1.6).cos() * 0.14
                    + (t - 0.5) * 0.24;
                rect.lerp_inside(egui::vec2(x, y))
            })
            .collect();
        let color = secondary.lerp_to_gamma(accent, t);
        painter.add(egui::Shape::line(
            points,
            egui::Stroke::new(1.5, color.gamma_multiply(0.4 + t * 0.6)),
        ));
    }
}

/// What the About page asks of the app.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Asked {
    Nothing,
    CheckForUpdates,
    /// Show again the update bar that Later or Skip hid.
    ShowUpdate,
    /// Open the support bundle window.
    SupportBundle,
}

/// `bar_hidden`: a newer release is out but its bar was put away (Later, or
/// Skip this version), so About must not point at it.
pub fn about(
    ui: &mut Ui,
    update: &crate::backend::UpdateState,
    bar_hidden: bool,
    frames: Option<crate::frames::Summary>,
    diagnostics: &dyn Fn() -> String,
) -> Asked {
    let mut asked = Asked::Nothing;
    let mut bundle = false;
    let mut area = egui::ScrollArea::vertical().id_salt("about");
    if let Some(y) = crate::theme::take_scroll(ui, "about") {
        area = area.vertical_scroll_offset(y);
    }
    let out = area.show(ui, |ui| {
        asked = product_header(ui, update, bar_hidden);
        crate::release_notes::show(ui);
        highlights(ui);
        crate::theme::divider(ui);

        ui.horizontal_wrapped(|ui| {
            if !REPO.is_empty() {
                ui.hyperlink_to(crate::i18n::tr("Releases"), format!("{REPO}/releases"));
                ui.label("·");
                ui.hyperlink_to(
                    crate::i18n::tr("Report a problem or request a feature"),
                    format!("{REPO}/issues"),
                );
                ui.label("·");
            }
            if ui
                .link(crate::i18n::tr("Copy diagnostic information"))
                .on_hover_text(crate::i18n::tr(
                    "Version, Windows build, rights and display settings for a problem report. No process names, command lines, account names, paths or addresses.",
                ))
                .clicked()
            {
                ui.ctx().copy_text(diagnostics());
            }
            ui.label("·");
            if ui
                .link(crate::i18n::tr("Export support bundle…"))
                .on_hover_text(crate::i18n::tr(
                    "A text file to send with a problem report: diagnostics, service status and recent warnings and errors. You see all of it before saving.",
                ))
                .clicked()
            {
                bundle = true;
            }
            if !REPO.is_empty() {
                ui.label("·");
                ui.hyperlink_to(
                    crate::i18n::tr("Configuration reference"),
                    format!("{REPO}/blob/main/docs/configuration.md"),
                );
                ui.label("·");
                ui.hyperlink_to(
                    crate::i18n::tr("License (MIT)"),
                    format!("{REPO}/blob/main/LICENSE"),
                );
            }
        });
        ui.add_space(0.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(crate::i18n::tr("Criado por Ti-BrunoSaraiva @BRSinformatica"));
            ui.weak(crate::i18n::tr("MIT-licensed open source software."));
        });
        if let Some(f) = frames {
            ui.add_space(0.0);
            ui.weak(frame_timing(f));
        }
    });
    crate::theme::more_below(ui, "about", &out, ui.visuals().panel_fill);
    if bundle { Asked::SupportBundle } else { asked }
}

fn product_header(ui: &mut Ui, update: &crate::backend::UpdateState, bar_hidden: bool) -> Asked {
    use crate::backend::UpdateState;
    let mut check = false;
    let mut show_update = false;
    crate::theme::panel(ui, |ui| {
        let width = ui.available_width();
        let art = if width >= 800.0 { width * 0.38 } else { 0.0 };
        let header = ui
            .scope(|ui| {
                ui.set_width(width - art);
                ui.spacing_mut().item_spacing = egui::vec2(12.0, 8.0);
                // Drawn and uploaded once, not on every frame.
                let id = egui::Id::unique("about-logo-texture");
                let logo = ui
                    .data(|d| d.get_temp::<egui::TextureHandle>(id))
                    .unwrap_or_else(|| {
                        let texture = ui.ctx().load_texture(
                            "brswtm-logo",
                            egui::ColorImage::from_rgba_unmultiplied(
                                [128, 128],
                                &crate::logo::rgba(128),
                            ),
                            egui::TextureOptions::LINEAR,
                        );
                        ui.data_mut(|d| d.insert_temp(id, texture.clone()));
                        texture
                    });
                ui.horizontal(|ui| {
                    let size = 128.0;
                    egui::Frame::new()
                        .fill(crate::theme::PETROL)
                        .inner_margin(8)
                        .show(ui, |ui| {
                            ui.add(
                                egui::Image::new(&logo).fit_to_exact_size(egui::Vec2::splat(size)),
                            );
                        });
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.label(
                            RichText::new("BRS WTM")
                                .size(if art > 0.0 { 34.0 } else { 28.0 })
                                .strong(),
                        );
                        let version = ui.weak(crate::i18n::format(
                            "Version {0}  ·  MIT license  ·  written in Rust",
                            &[env!("CARGO_PKG_VERSION").to_owned()],
                        ));
                        crate::context_actions::menu(
                            &version.interact(egui::Sense::click()),
                            "about-version",
                            |ui| {
                                crate::context_actions::copy(
                                    ui,
                                    crate::i18n::tr("Version"),
                                    || env!("CARGO_PKG_VERSION").into(),
                                );
                                if !matches!(
                                    update,
                                    UpdateState::Checking
                                        | UpdateState::Installing(_)
                                        | UpdateState::ConfirmInstall { .. }
                                ) && crate::context_actions::action(
                                    ui,
                                    crate::i18n::tr("Check for updates"),
                                ) {
                                    check = true;
                                }
                            },
                        );
                    });
                });
                ui.label(
                    RichText::new(crate::i18n::tr(
                        "Gerenciador de tarefas e ferramentas de suporte para os PCs das lojas",
                    ))
                    .size(17.0),
                );
                ui.horizontal_wrapped(|ui| {
                    let status = match update {
                        UpdateState::Unknown => String::new(),
                        UpdateState::Checking => crate::i18n::tr("Checking for updates…").into(),
                        UpdateState::UpToDate => {
                            crate::i18n::tr("You have the latest version.").into()
                        }
                        UpdateState::Available(r) if bar_hidden => {
                            crate::i18n::format("Version {0} is available.", &[r.version_text()])
                        }
                        UpdateState::Available(r) => {
                            let __wtm_i18n_0 = &(r.version_text());
                            crate::i18n::format(
                                "Version {0} is available (see the bar at the top).",
                                std::slice::from_ref(__wtm_i18n_0),
                            )
                        }
                        UpdateState::Installing(r) => {
                            let __wtm_i18n_0 = &(r.version_text());
                            crate::i18n::format(
                                "Installing {0}…",
                                std::slice::from_ref(__wtm_i18n_0),
                            )
                        }
                        UpdateState::ConfirmInstall {
                            release, sha256, ..
                        } => {
                            let hex: String = sha256.iter().map(|b| format!("{b:02X}")).collect();
                            crate::i18n::format(
                                "Confirm installing {0} (SHA-256 {1}).",
                                &[release.version_text(), hex],
                            )
                        }
                        UpdateState::Failed(e) => {
                            crate::i18n::format("Update check failed: {0}", std::slice::from_ref(e))
                        }
                    };
                    if crate::theme::primary_action(
                        ui,
                        !matches!(
                            update,
                            UpdateState::Checking
                                | UpdateState::Installing(_)
                                | UpdateState::ConfirmInstall { .. }
                        ),
                        crate::i18n::tr("Check for updates"),
                    )
                    .clicked()
                    {
                        check = true;
                    }
                    if !status.is_empty() {
                        ui.add(egui::Label::new(RichText::new(status).weak()).wrap());
                    }
                    if bar_hidden
                        && matches!(update, UpdateState::Available(_))
                        && ui.button(crate::i18n::tr("Show the update")).clicked()
                    {
                        show_update = true;
                    }
                });
            })
            .response
            .rect;
        if art > 0.0 {
            signal(
                ui,
                egui::Rect::from_min_max(
                    header.right_top() + egui::vec2(16.0, 0.0),
                    egui::pos2(ui.max_rect().right(), header.bottom()),
                ),
            );
        }
        ui.separator();
        ui.horizontal_wrapped(|ui| {
            ui.label(crate::i18n::tr(
                "Criado por Ti-BrunoSaraiva @BRSinformatica",
            ));
        });
    });
    if show_update {
        Asked::ShowUpdate
    } else if check {
        Asked::CheckForUpdates
    } else {
        Asked::Nothing
    }
}

fn highlights(ui: &mut Ui) {
    use crate::navigation::Icon;
    let features = HIGHLIGHTS.into_iter().zip([
        Icon::Cpu,
        Icon::Shield,
        Icon::Sensors,
        Icon::Services,
        Icon::Network,
        Icon::About,
    ]);
    let columns = if ui.available_width() >= 1050.0 {
        3
    } else if ui.available_width() >= 760.0 {
        2
    } else {
        1
    };
    let mut features = features.peekable();
    while features.peek().is_some() {
        ui.columns(columns, |row| {
            for (column, ((title, text), icon)) in row.iter_mut().zip(&mut features) {
                crate::theme::panel(column, |ui| {
                    ui.set_min_height(if columns == 3 { 108.0 } else { 82.0 });
                    ui.horizontal(|ui| {
                        crate::navigation::badge(ui, icon, crate::theme::accent_text(ui));
                        ui.add(
                            egui::Label::new(
                                RichText::new(crate::i18n::tr(title)).size(16.0).strong(),
                            )
                            .wrap(),
                        );
                    });
                    // Columns justify labels by default, leaving large gaps in short lines.
                    ui.vertical(|ui| {
                        ui.add(egui::Label::new(crate::i18n::tr(text)).wrap());
                    });
                });
            }
        });
    }
}

/// How quickly the window draws, from the last few hundred frames.
fn frame_timing(f: crate::frames::Summary) -> String {
    let ms =
        |d: std::time::Duration| crate::i18n::decimal(format!("{:.1}", d.as_secs_f64() * 1000.0));
    crate::i18n::format(
        "Window drawing: {0} ms on average, {1} ms for 95% of frames, {2} ms at worst",
        &[ms(f.average), ms(f.p95), ms(f.slowest)],
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui_kittest::kittest::Queryable;

    #[test]
    fn about_identifies_the_project_company_and_official_links() {
        let mut h = egui_kittest::Harness::builder()
            .allow_missing_glyphs()
            .with_size([1100.0, 900.0])
            .build_ui(|ui| {
                about(
                    ui,
                    &crate::backend::UpdateState::UpToDate,
                    false,
                    None,
                    &|| "diagnostics".into(),
                );
            });
        h.run();
        assert!(
            h.query_by_label("Criado por Ti-BrunoSaraiva @BRSinformatica")
                .is_some()
        );
        assert!(
            h.query_all_by_label_contains(env!("CARGO_PKG_VERSION"))
                .next()
                .is_some()
        );
        // The running version's release notes are built in.
        assert!(
            h.query_by_label(&format!("What's new in {}", env!("CARGO_PKG_VERSION")))
                .is_some()
        );
        assert!(h.query_by_label_contains("Health report").is_some());
        assert!(h.query_by_label("You have the latest version.").is_some());
        h.get_by_label("Copy diagnostic information").scroll_to_me();
        h.run();
        h.get_by_label("Copy diagnostic information").click();
        h.step();
        assert!(h.output().platform_output.commands.iter().any(|command| {
            matches!(command, egui::OutputCommand::CopyText(text) if text == "diagnostics")
        }));
    }

    #[test]
    fn about_shows_where_the_update_check_stands() {
        use crate::backend::UpdateState;
        for (state, text) in [
            (
                UpdateState::Failed("offline".into()),
                "Update check failed: offline",
            ),
            (UpdateState::Checking, "Checking for updates…"),
        ] {
            let mut h = egui_kittest::Harness::builder()
                .allow_missing_glyphs()
                .with_size([1100.0, 900.0])
                .build_ui(|ui| {
                    about(ui, &state, false, None, &String::new);
                });
            h.run();
            assert!(h.query_by_label(text).is_some(), "{text}");
        }
        let mut h = egui_kittest::Harness::builder()
            .allow_missing_glyphs()
            .build_ui(|ui| {
                about(ui, &UpdateState::Unknown, false, None, &String::new);
            });
        h.run();
        assert!(h.query_by_label("Check for updates").is_some());
    }
}

use anvil::{
    discovery::{self, Inventory, Kind, KINDS},
    launch,
    patch::{Diff, Row},
    spoof::{self, SpoofSource},
    state::{self, Distribution},
};
use eframe::egui::{self, pos2, vec2, Color32 as Color, RichText, Stroke, Ui};
use std::{
    path::PathBuf,
    process::{Child, Command},
    time::Duration,
};

const BG: Color = Color::from_rgb(245, 246, 250);
const CARD: Color = Color::from_rgb(255, 255, 255);
const BORDER: Color = Color::from_rgb(226, 229, 235);
const MUTED: Color = Color::from_rgb(104, 112, 126);
const INK: Color = Color::from_rgb(28, 31, 38);
const ACCENT: Color = Color::from_rgb(88, 101, 242);
const SOFT: Color = Color::from_rgb(235, 238, 244);
const GREEN: Color = Color::from_rgb(46, 160, 90);
const ERROR: Color = Color::from_rgb(214, 69, 65);

fn panel() -> egui::Frame {
    egui::Frame::new()
        .fill(CARD)
        .stroke(Stroke::new(1.0_f32, BORDER))
        .corner_radius(14)
        .inner_margin(18)
}
fn small(ui: &mut Ui, text: impl Into<String>) {
    ui.label(RichText::new(text).size(13.).color(MUTED));
}
fn action(ui: &mut Ui, label: &str, width: f32, enabled: bool, primary: bool) -> bool {
    let (fill, fg) = if primary {
        (ACCENT, Color::WHITE)
    } else {
        (SOFT, INK)
    };
    let button = |ui: &mut Ui| {
        ui.add_enabled(
            enabled,
            egui::Button::new(RichText::new(label).strong().color(fg))
                .fill(fill)
                .corner_radius(8)
                .min_size(vec2(width, 35.)),
        )
        .clicked()
    };
    if ui.layout().main_dir().is_vertical() {
        ui.vertical_centered(button).inner
    } else {
        button(ui)
    }
}

// Draw the anvil mark at the current display scale.
fn logo(ui: &mut Ui) {
    let (rect, _) = ui.allocate_exact_size(vec2(38., 38.), egui::Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, 10., ACCENT);
    let point = |x, y| rect.min + vec2(x, y);
    for vertices in [
        &[(4., 12.), (30., 12.), (28., 18.), (11., 18.)][..],
        &[(15., 17.), (25., 17.), (24., 23.), (16., 23.)],
        &[(16., 22.), (24., 22.), (29., 27.), (11., 27.)],
        &[(15., 10.), (31., 10.), (31., 13.), (15., 13.)],
    ] {
        p.add(egui::Shape::convex_polygon(
            vertices.iter().map(|&(x, y)| point(x, y)).collect(),
            Color::WHITE,
            Stroke::NONE,
        ));
    }
}

// Official Discord logo (simple-icons, white glyph) tinted per channel.
fn discord_mark(ui: &mut Ui, kind: Kind, tex: Option<&egui::TextureHandle>) {
    let accent = match kind {
        Kind::StableElectron => Color::from_rgb(88, 101, 242), // blurple
        Kind::CanaryElectron => Color::from_rgb(245, 166, 35), // canary gold
        Kind::CanaryPhoenix => Color::from_rgb(240, 91, 91),   // phoenix red
    };
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 86.), egui::Sense::hover());
    let p = ui.painter_at(r);
    let c = r.center();

    p.circle_filled(c, 34., accent.gamma_multiply(0.12));

    if let Some(tex) = tex {
        let size = vec2(56., 56.);
        let rect = egui::Rect::from_center_size(c, size);
        let uv = egui::Rect::from_min_max(pos2(0., 0.), pos2(1., 1.));
        p.image(tex.id(), rect, uv, accent);
    }
}

struct Anvil {
    prefs: bool,
    discord_tex: Option<egui::TextureHandle>,
    spoof: Option<spoof::SpoofProfile>,
    inventory: Inventory,
    builds: [Option<PathBuf>; 3],
    active: Option<Distribution>,
    children: Vec<(Kind, Child, Option<anvil::proxy::ProxyGuard>)>,
    from: Kind,
    to: Kind,
    diff: Option<Diff>,
    notice: Option<(Color, String)>,
}

impl Default for Anvil {
    fn default() -> Self {
        Self {
            prefs: false,
            discord_tex: None,
            spoof: spoof::load(),
            inventory: Inventory::default(),
            builds: Default::default(),
            active: None,
            children: Vec::new(),
            from: Kind::StableElectron,
            to: Kind::CanaryPhoenix,
            diff: None,
            notice: None,
        }
    }
}

impl Anvil {
    fn refresh(&mut self) {
        self.diff = None;
        self.notice = None;
        self.inventory = discovery::scan().unwrap_or_else(|e| Inventory {
            installs: vec![],
            warnings: vec![format!("{e:#}")],
        });
        self.active = match state::active_distribution() {
            Ok(dist) => Some(dist),
            Err(e) => {
                self.inventory.warnings.push(format!("{e:#}"));
                None
            }
        };
        for (i, kind) in KINDS.into_iter().enumerate() {
            let selected = &mut self.builds[i];
            if !self
                .inventory
                .installs
                .iter()
                .any(|v| v.kind == kind && Some(&v.exe) == selected.as_ref())
            {
                *selected = self.inventory.latest(kind).map(|v| v.exe.clone());
            }
        }
    }
    fn failed(&mut self, e: impl std::fmt::Display) {
        self.notice = Some((ERROR, format!("{e:#}")));
    }
    fn success(&mut self, msg: impl Into<String>) {
        self.notice = Some((GREEN, msg.into()));
    }

    fn header(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            logo(ui);
            ui.label(RichText::new("Anvil").size(25.).strong());
            ui.add_space(16.);
            for (tab, title) in [(false, "Launcher"), (true, "Import settings")] {
                let current = tab == self.prefs;
                let label =
                    RichText::new(title)
                        .size(15.)
                        .color(if current { ACCENT } else { MUTED });
                if ui
                    .add(
                        egui::Button::new(label)
                            .min_size(vec2(if tab { 138. } else { 98. }, 36.))
                            .fill(if current { SOFT } else { BG })
                            .corner_radius(8),
                    )
                    .clicked()
                    && !current
                {
                    self.prefs = tab;
                    self.notice = None;
                    self.diff = None;
                }
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if action(ui, "Refresh", 94., true, false) {
                    self.refresh();
                }
            });
        });
    }

    fn card(&mut self, ui: &mut Ui, index: usize, kind: Kind) {
        panel().show(ui, |ui| {
            let w = ui.available_width();
            ui.set_min_width(w);
            let tex = self.discord_tex.clone();
            discord_mark(ui, kind, tex.as_ref());
            ui.label(RichText::new(kind.label()).size(20.).strong());
            let selected = &mut self.builds[index];
            let builds: Vec<_> = self
                .inventory
                .installs
                .iter()
                .filter(|i| i.kind == kind)
                .collect();
            let found = !builds.is_empty();
            let default = self.active.is_some_and(|d| d.kind() == kind);
            let subtitle = if !found {
                "Not detected"
            } else if default {
                "Canary default"
            } else if kind == Kind::StableElectron {
                "Stable channel"
            } else {
                "Installed"
            };
            ui.horizontal(|ui| {
                let (r, _) = ui.allocate_exact_size(vec2(9., 10.), egui::Sense::hover());
                ui.painter()
                    .circle_filled(r.center(), 3.5, if found { GREEN } else { MUTED });
                small(ui, subtitle);
            });
            ui.add_space(6.);
            let version = builds
                .iter()
                .find(|i| Some(&i.exe) == selected.as_ref())
                .map_or_else(|| "No version found".into(), |i| format!("v{}", i.version));
            ui.add_enabled_ui(builds.len() > 1, |ui| {
                egui::ComboBox::from_id_salt(("build", index))
                    .width(w)
                    .selected_text(version)
                    .show_ui(ui, |ui| {
                        for inst in &builds {
                            ui.selectable_value(
                                selected,
                                Some(inst.exe.clone()),
                                format!("v{}", inst.version),
                            );
                        }
                    });
            });
            ui.add_space(5.);
            let running = self.children.iter().any(|(k, ..)| *k == kind);
            if action(
                ui,
                if running { "Running" } else { "Launch" },
                w,
                found && !running,
                true,
            ) {
                if let Some(inst) = builds.iter().find(|i| Some(&i.exe) == selected.as_ref()) {
                    let spawned = if kind == Kind::CanaryPhoenix {
                        launch::spawn_gated(inst).map(|(c, g)| (c, Some(g)))
                    } else {
                        launch::spawn(inst).map(|c| (c, None))
                    };
                    match spawned {
                        Ok((child, guard)) => {
                            self.children.push((kind, child, guard));
                            self.success(format!("Started {}", kind.label()));
                        }
                        Err(e) => self.failed(e),
                    }
                }
            }
            if action(ui, "Open data folder", w, found, false) {
                let result = kind.data().and_then(|path| {
                    anyhow::ensure!(path.is_dir(), "Missing folder: {}", path.display());
                    Command::new("explorer.exe").arg(path).spawn()?;
                    Ok(())
                });
                if let Err(e) = result {
                    self.failed(e);
                }
            }
        });
    }

    fn launcher(&mut self, ui: &mut Ui) {
        ui.heading("Your clients");
        small(
            ui,
            if self.inventory.installs.is_empty() {
                "No clients detected. Install Discord or Discord Canary, then select Refresh."
            } else {
                "Choose a build to launch. The newest version is selected on first scan."
            },
        );
        ui.add_space(8.);
        ui.columns(3, |columns| {
            for (idx, kind) in KINDS.into_iter().enumerate() {
                self.card(&mut columns[idx], idx, kind);
            }
        });
        ui.add_space(10.);
        panel().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.set_max_width(ui.available_width() - 300.);
                    ui.label(RichText::new("Canary default").strong().size(17.));
                    small(ui, "Used next time you open the Canary launcher.");
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    for (d, label) in [
                        (Distribution::Phoenix, "Phoenix"),
                        (Distribution::Electron, "Electron"),
                    ] {
                        let enabled = self.inventory.latest(d.kind()).is_some();
                        let active = enabled && self.active == Some(d);
                        let text = if active {
                            format!("{label}  (set)")
                        } else {
                            label.into()
                        };
                        if action(ui, &text, 126., enabled, active) && !active {
                            match state::set_distribution(d) {
                                Ok(backup) => {
                                    self.active = Some(d);
                                    let msg = backup
                                        .map(|p| format!("  Backup: {}", p.display()))
                                        .unwrap_or_default();
                                    self.success(format!("Canary default set to {label}.{msg}"));
                                }
                                Err(e) => self.failed(e),
                            }
                        }
                    }
                });
            });
        });
    }

    fn spoof_pick(&mut self, ui: &mut Ui) {
        ui.vertical_centered(|ui| {
            ui.add_space(48.);
            ui.heading(RichText::new("Import client profile").size(26.));
            ui.add_space(6.);
            small(
                ui,
                "Choose which Electron Discord install Anvil should mirror.",
            );
            ui.add_space(28.);
        });
        ui.columns(2, |cols| {
            cols[0].vertical_centered(|ui| self.spoof_card(ui, SpoofSource::Stable));
            cols[1].vertical_centered(|ui| self.spoof_card(ui, SpoofSource::Canary));
        });
        if let Some((color, msg)) = &self.notice {
            ui.add_space(16.);
            ui.colored_label(*color, msg);
        }
    }

    fn spoof_card(&mut self, ui: &mut Ui, source: SpoofSource) {
        let version = self
            .inventory
            .latest(source.kind())
            .map(|i| format!("v{}", i.version))
            .unwrap_or_else(|| "not detected".into());
        let found = self.inventory.latest(source.kind()).is_some();
        panel().show(ui, |ui| {
            ui.set_min_width(300.);
            ui.set_min_height(180.);
            ui.heading(source.label());
            ui.add_space(8.);
            small(ui, &version);
            ui.add_space(16.);
            if action(ui, "Import profile", 140., found, true) {
                match spoof::import(source) {
                    Ok(p) => {
                        self.spoof = Some(p);
                        self.success(format!("Imported {} profile", source.label()));
                    }
                    Err(e) => self.failed(e),
                }
            }
        });
    }

    fn compare(&mut self) {
        self.notice = None;
        self.diff = None;
        match Diff::read(self.from, self.to) {
            Ok(diff) => self.diff = Some(diff),
            Err(e) => self.failed(e),
        }
    }

    fn settings(&mut self, ui: &mut Ui) {
        ui.heading("Import settings");
        small(ui,"Compare local preferences. Only checked settings will change. Account data stays separate.");
        ui.add_space(8.);
        let previous = (self.from, self.to);
        panel().show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            ui.horizontal(|ui| {
                for (label, value) in [("From", &mut self.from), ("To", &mut self.to)] {
                    small(ui, label);
                    egui::ComboBox::from_id_salt(label)
                        .width(174.)
                        .selected_text(value.label())
                        .show_ui(ui, |ui| {
                            for kind in KINDS {
                                ui.selectable_value(value, kind, kind.label());
                            }
                        });
                }
                if previous != (self.from, self.to) {
                    self.diff = None;
                    self.notice = None;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if action(ui, "Compare", 118., self.from != self.to, true) {
                        self.compare();
                    }
                });
            });
        });
        ui.add_space(8.);
        let Some(diff) = &mut self.diff else {
            small(
                ui,
                if self.from == self.to {
                    "Choose two different clients."
                } else {
                    "Select Compare to preview changes before importing."
                },
            );
            return;
        };
        let mut apply = false;
        let mut select_all = false;
        panel().show(ui,|ui|{
            let width=ui.available_width();
            ui.set_min_width(width);
            ui.horizontal(|ui| {
                small(ui, "Settings to import");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Select all").clicked() { select_all = true; }
                    if ui.button("Clear").clicked() {
                        for row in &mut diff.rows { row.selected = false; }
                    }
                });
            });
            ui.add_space(4.);
            if select_all {
                for row in &mut diff.rows { row.selected = row.available(); }
            }
            egui::Grid::new("prefs").striped(true).min_col_width((width-60.)/3.).min_row_height(28.).show(ui,|ui|{
                for label in ["Setting","Current destination","New value"]{small(ui,label);}
                ui.end_row();
                for row in &mut diff.rows{
                    ui.add_enabled(row.available(),egui::Checkbox::new(&mut row.selected,row.field.name()));
                    ui.monospace(Row::display(&row.target));
                    ui.colored_label(if row.available(){ACCENT}else{MUTED},Row::display(&row.source));
                    ui.end_row();
                }
            });
            ui.add_space(8.);
            small(ui,"Only changed, compatible values are selectable. A dash means missing or unsupported.");
            small(ui,"Close Discord before importing. Anvil saves a backup beside the destination file.");
            let count=diff.rows.iter().filter(|r|r.selected).count();
            if action(ui,&format!("Import selected  ({count})"),190.,count>0,true){apply=true;}
        });
        if apply {
            match diff.apply() {
                Ok(backup) => {
                    self.compare();
                    if self.notice.is_none() {
                        self.success(format!("Settings saved. Backup: {}", backup.display()));
                    }
                }
                Err(e) => self.failed(e),
            }
        }
    }

    fn draw(&mut self, ctx: &egui::Context) {
        let mut result = None;
        self.children
            .retain_mut(|(kind, child, _guard)| match child.try_wait() {
                Ok(None) => true,
                Ok(Some(status)) => {
                    result = Some((
                        if status.success() { MUTED } else { ERROR },
                        format!("{} exited with {status}", kind.label()),
                    ));
                    false
                }
                Err(e) => {
                    result = Some((ERROR, e.to_string()));
                    false
                }
            });
        if result.is_some() {
            self.notice = result;
        }
        if !self.children.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(500));
        }
        egui::CentralPanel::default()
            .frame(egui::Frame::new().fill(BG).inner_margin(24))
            .show(ctx, |ui| {
                if self.spoof.is_none() {
                    self.spoof_pick(ui);
                    return;
                }
                self.header(ui);
                ui.add_space(8.);
                ui.separator();
                ui.add_space(8.);
                egui::ScrollArea::vertical()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        if self.prefs {
                            self.settings(ui);
                        } else {
                            self.launcher(ui);
                        }
                        ui.add_space(6.);
                        if let Some((color, msg)) = &self.notice {
                            ui.colored_label(*color, msg);
                        }
                        if !self.prefs {
                            for warning in &self.inventory.warnings {
                                ui.colored_label(ERROR, warning);
                            }
                        }
                    });
            });
    }
}

impl eframe::App for Anvil {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        self.draw(ctx);
    }
}

fn style(ctx: &egui::Context) {
    let mut style = (*ctx.style()).clone();
    style.visuals = egui::Visuals::light();
    style.visuals.override_text_color = Some(INK);
    style.visuals.panel_fill = BG;
    style.visuals.window_fill = CARD;
    style.visuals.selection.bg_fill = Color::from_rgb(221, 226, 255);
    style.visuals.selection.stroke = Stroke::new(1.0_f32, ACCENT);
    style.visuals.widgets.inactive.weak_bg_fill = SOFT;
    style.visuals.widgets.inactive.bg_fill = SOFT;
    style.visuals.widgets.hovered.bg_stroke = Stroke::new(1.0_f32, ACCENT);
    style.spacing.item_spacing = vec2(12., 8.);
    style.spacing.interact_size.y = 27.;
    style
        .text_styles
        .insert(egui::TextStyle::Heading, egui::FontId::proportional(24.));
    style
        .text_styles
        .insert(egui::TextStyle::Body, egui::FontId::proportional(15.));
    style
        .text_styles
        .insert(egui::TextStyle::Button, egui::FontId::proportional(14.));
    ctx.set_style(style);
}
fn load_discord_icon() -> Option<egui::IconData> {
    let img = image::load_from_memory(include_bytes!("../assets/discord.ico"))
        .ok()?
        .to_rgba8();
    let (w, h) = img.dimensions();
    Some(egui::IconData {
        rgba: img.into_raw(),
        width: w,
        height: h,
    })
}

fn load_discord_texture(ctx: &egui::Context) -> Option<egui::TextureHandle> {
    let img = image::load_from_memory(include_bytes!("../assets/discord.png"))
        .ok()?
        .to_rgba8();
    let size = [img.width() as usize, img.height() as usize];
    let ci = egui::ColorImage::from_rgba_unmultiplied(size, img.as_raw());
    Some(ctx.load_texture("discord-mark", ci, egui::TextureOptions::LINEAR))
}

pub fn run() -> eframe::Result<()> {
    let mut viewport = egui::ViewportBuilder::default()
        .with_title(concat!("Anvil ", env!("CARGO_PKG_VERSION")))
        .with_inner_size([960., 686.])
        .with_min_inner_size([800., 520.]);
    if let Some(icon) = load_discord_icon() {
        viewport = viewport.with_icon(std::sync::Arc::new(icon));
    }
    let options = eframe::NativeOptions {
        viewport,
        ..Default::default()
    };
    eframe::run_native(
        "Anvil",
        options,
        Box::new(|cc| {
            style(&cc.egui_ctx);
            let mut app = Anvil {
                discord_tex: load_discord_texture(&cc.egui_ctx),
                ..Default::default()
            };
            app.refresh();
            Ok(Box::new(app))
        }),
    )
}
#[cfg(test)]
#[path = "gui_test.rs"]
mod gui_test;

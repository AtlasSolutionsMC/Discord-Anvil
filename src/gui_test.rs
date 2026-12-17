use super::*;
use anvil::discovery::DiscordInstall;

#[test]
fn both_pages_fit_minimum_and_default_widths() {
    for (width, height) in [(800., 520.), (960., 686.)] {
        for prefs in [false, true] {
            let ctx = egui::Context::default();
            style(&ctx);
            let mut app = Anvil {
                prefs,
                active: Some(Distribution::Phoenix),
                spoof: Some(spoof::SpoofProfile {
                    channel: "canary".into(),
                    client_version: "1.0.1".into(),
                    sentry_dist: "canary-win-x64".into(),
                    source_exe: PathBuf::from("C:/x/DiscordCanary.exe"),
                    imported_at_unix: 1,
                }),
                ..Default::default()
            };
            for (idx, kind) in KINDS.iter().copied().enumerate() {
                let exe = PathBuf::from(kind.label());
                app.inventory.installs.push(DiscordInstall {
                    kind,
                    exe: exe.clone(),
                    version: format!("{}.0.1234", idx + 1),
                });
                app.builds[idx] = Some(exe);
            }
            if prefs {
                app.diff=Some(Diff::compare(app.from,app.to,r#"{"WINDOW_BOUNDS":{"width":1280,"height":720,"x":30,"y":30},"IS_MAXIMIZED":false}"#.into(),r#"{"desktop.window_state":{"width":1100,"height":750,"x":30,"y":10,"maximized":true}}"#.into()).unwrap());
            }
            let size = vec2(width, height);
            let out = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, size)),
                    ..Default::default()
                },
                |ctx| app.draw(ctx),
            );
            let mut found = false;
            for shape in &out.shapes {
                if let egui::Shape::Text(t) = &shape.shape {
                    let text = t.galley.text();
                    assert!(
                        t.pos.x >= 0. && t.pos.x + t.galley.size().x <= width,
                        "Overflow: {text}"
                    );
                    if text == if prefs { "Compare" } else { "Launch" } {
                        found = true;
                    }
                }
            }
            assert!(found);
        }
    }
}

use super::*;
fn image_item() -> Item {
    media::import(
        "teste.png".into(),
        include_bytes!("../assets/icon.png").to_vec(),
        Pos2::ZERO,
    )
    .unwrap()
}
#[test]
fn archive() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("teste.kaze");
    let mut t = Tab::default();
    t.cam.zoom = 1.35;
    t.scene.items = vec![Arc::new(image_item()), Arc::new(image_item())];
    t.scene.cables.push(Cable {
        id: id(),
        from_id: t.scene.items[0].id,
        from_side: 1,
        to_id: t.scene.items[1].id,
        to_side: 3,
        arrow: 0,
        label: String::new(),
        color: [122; 3],
    });
    save(&t, &path).unwrap();
    assert_eq!(
        zip::ZipArchive::new(std::fs::File::open(&path).unwrap())
            .unwrap()
            .len(),
        2
    );
    let mut loaded = open(&path).unwrap();
    assert_eq!(loaded.cam.zoom, 1.35);
    assert_eq!(loaded.scene.items[1].id, loaded.scene.cables[0].to_id);
    save(&loaded, &path).unwrap();
    save(&loaded, &path).unwrap();
    let a = loaded.scene.items[0].src.as_ref().unwrap();
    assert_eq!(a.bytes().unwrap(), include_bytes!("../assets/icon.png"));
    assert!(matches!(media::decode(a), Ok(Reply::Pixels(..))));
    Arc::make_mut(&mut loaded.scene.items[0]).src = None;
    assert!(save(&loaded, &path).is_err());
    assert!(open(&path).is_ok());
}
#[test]
fn undo_drag() {
    let mut t = Tab::default();
    t.scene.items.push(Arc::new(image_item()));
    let initial_x = t.scene.items[0].x;
    t.commit();
    for n in 0..200 {
        for x in 0..10 {
            Arc::make_mut(&mut t.scene.items[0]).x = (10 * n + x) as f32
        }
        t.commit()
    }
    for _ in 0..200 {
        t.travel(false)
    }
    assert_eq!(t.scene.items[0].x, initial_x);
    assert!(!t.hist.can(false));
    t.travel(true);
    assert_eq!(t.scene.items[0].x, 9.);
    t.sel.insert(t.scene.items[0].id);
    t.remove_selected();
    t.commit();
    assert!(!t.hist.can(true))
}
#[test]
fn geometry() {
    let r = Rect::from_min_size(Pos2::ZERO, vec2(900., 600.));
    let mut cam = Camera::default();
    let p = pos2(209., 387.);
    let world = cam.world(r, p);
    cam.scale(r, p, 2.4);
    assert!(cam.world(r, p).distance(world) < 0.001);
    let v = controls(p, 1, pos2(500., 300.), 0);
    assert!(near(v, sample(v, 0.35)));
    assert!(!near(v, Pos2::ZERO))
}
#[test]
fn input() {
    let c = Context::default();
    setup(&c);
    let mut a = App {
        updates: Default::default(),
        tabs: vec![Tab::default()],
        timer: Instant::now(),
        media: Media::new(c.clone()),
        clip: Scene::default(),
        a: 0,
        drag_tab: None,
    };
    let run = |app: &mut App, events: Vec<Event>| {
        let _ = c.run(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1000., 700.))),
                events,
                ..Default::default()
            },
            |c| app.render(c),
        );
    };
    let key = |key| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    let p = pos2(250., 250.);
    run(&mut a, vec![Event::PointerMoved(p)]);
    run(&mut a, vec![key(Key::T), Event::Text("t".into())]);
    run(&mut a, vec![]);
    assert!(a.tabs[0].edit.is_some());
    run(&mut a, vec![Event::Text("Olá".into())]);
    run(&mut a, vec![key(Key::Escape)]);
    assert_eq!(a.tabs[0].scene.items[0].text, "Olá");
    run(&mut a, vec![]);
    run(
        &mut a,
        vec![Event::PointerMoved(pos2(680., 320.)), key(Key::C)],
    );
    run(&mut a, vec![]);
    run(&mut a, vec![key(Key::Escape)]);
    run(&mut a, vec![]);
    assert_eq!(a.tabs[0].scene.items.len(), 2);
    let button = |pos, pressed| Event::PointerButton {
        pos,
        pressed,
        button: PointerButton::Primary,
        modifiers: Modifiers::NONE,
    };
    let first = &a.tabs[0].scene.items[0];
    let start = pos2(680. - first.w / 2., 320.);
    let end = pos2(268., 260.);
    run(
        &mut a,
        vec![Event::PointerMoved(start), button(start, true)],
    );
    run(&mut a, vec![Event::PointerMoved(end)]);
    run(&mut a, vec![button(end, false)]);
    assert_eq!(a.tabs[0].scene.cables.len(), 1);
    a.tabs[0].travel(false);
    assert!(a.tabs[0].scene.cables.is_empty())
}

#[test]
fn recovery_isolated() {
    // Executa em outro processo para isolar APPDATA de documentos reais.
    if std::env::var_os("KAZE_RECOVERY_TEST").is_none() {
        let tmp = tempfile::tempdir().unwrap();
        let result = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "tests::recovery_isolated"])
            .env("APPDATA", tmp.path())
            .env("KAZE_RECOVERY_TEST", "1")
            .status()
            .unwrap();
        assert!(result.success());
        return;
    }
    let mut t = Tab::default();
    t.scene.items.push(Arc::new(image_item()));
    t.commit();
    t.autosave().unwrap();
    assert!(recover().is_empty());
    drop(t);
    let mut other = recover();
    assert_eq!(other.len(), 1);
    assert!(other[0].dirty);
    assert!(other[0].path.is_none());
    let a = other[0].scene.items[0].src.as_ref().unwrap();
    assert!(media::decode(a).is_ok());
    other[0].cleanup();
    assert!(recover().is_empty())
}
#[test]
fn worker() {
    let c = Context::default();
    let mut m = Media::new(c.clone());
    let icon = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/icon.png");
    m.tx.send(Job::Import(1, Pos2::ZERO, vec![icon.clone(), icon]))
        .unwrap();
    let Reply::Batch(_, items) = m.rx.recv_timeout(Duration::from_secs(5)).unwrap() else {
        panic!()
    };
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].asset, items[1].asset);
    assert!(m.texture(&items[0], false).is_none());
    let Reply::Pixels(k, b, s) = m.rx.recv_timeout(Duration::from_secs(5)).unwrap() else {
        panic!()
    };
    m.upload(&c, k, b, s);
    assert_ne!(m.texture(&items[0], true), m.texture(&items[1], false));
}

#[test]
#[ignore = "requer permissão para criar uma estação de janelas de teste"]
fn isolated_clipboard() {
    if std::env::var_os("KAZE_CLIP_TEST").is_none() {
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "--ignored",
                "--exact",
                "tests::isolated_clipboard",
                "--nocapture",
            ])
            .env("KAZE_CLIP_TEST", "1")
            .status()
            .unwrap();
        assert!(status.success());
        return;
    }
    #[link(name = "user32")]
    extern "system" {
        fn CreateWindowStationW(name: *const u16, flags: u32, access: u32, attr: usize) -> usize;
        fn GetProcessWindowStation() -> usize;
        fn SetProcessWindowStation(handle: usize) -> i32;
    }
    let name: Vec<_> = format!("KAZE-test-{}\0", std::process::id())
        .encode_utf16()
        .collect();
    unsafe {
        let old = GetProcessWindowStation();
        let new = CreateWindowStationW(name.as_ptr(), 0, 0x000f037f, 0);
        assert_ne!(new, 0);
        assert_ne!(new, old);
        assert_ne!(SetProcessWindowStation(new), 0);
        assert_eq!(GetProcessWindowStation(), new);
    }
    std::thread::spawn(|| {
        let mut cb = arboard::Clipboard::new().unwrap();
        cb.set_image(arboard::ImageData {
            width: 2,
            height: 2,
            bytes: vec![255; 16].into(),
        })
        .unwrap();
        let c = Context::default();
        setup(&c);
        let mut a = App {
            updates: Default::default(),
            tabs: vec![Tab::default()],
            a: 0,
            drag_tab: None,
            media: Media::new(c.clone()),
            timer: Instant::now(),
            clip: Scene::default(),
        };
        let _ = c.run(
            RawInput {
                modifiers: Modifiers::CTRL,
                events: vec![Event::Key {
                    key: Key::V,
                    physical_key: None,
                    pressed: false,
                    repeat: false,
                    modifiers: Modifiers::CTRL,
                }],
                ..Default::default()
            },
            |c| a.render(c),
        );
        let reply = a.media.rx.recv_timeout(Duration::from_secs(3)).unwrap();
        let Reply::Batch(_, list) = reply else {
            panic!("clipboard")
        };
        assert!(list[0].text.starts_with("Pasted image "));
        assert!(media::decode(list[0].src.as_ref().unwrap()).is_ok());
    })
    .join()
    .unwrap();
}

#[test]
fn topbar_controls() {
    let c = Context::default();
    setup(&c);
    let mut app = App {
        updates: Default::default(),
        tabs: vec![Tab::default()],
        timer: Instant::now(),
        media: Media::new(c.clone()),
        clip: Scene::default(),
        a: 0,
        drag_tab: None,
    };
    let click = |a: &mut App, x: f32| {
        let pos = pos2(x, 23.);
        let mut cmds = vec![];
        for pressed in [None, Some(true), Some(false)] {
            let mut events = vec![Event::PointerMoved(pos)];
            if let Some(pressed) = pressed {
                events.push(Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                })
            }
            let out = c.run(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1152., 740.))),
                    events,
                    ..Default::default()
                },
                |c| a.render(c),
            );
            cmds.extend(
                out.viewport_output[&ViewportId::ROOT]
                    .commands
                    .iter()
                    .cloned(),
            );
        }
        cmds
    };
    click(&mut app, 380.);
    assert_eq!((app.a, app.tabs.len()), (1, 2));
    click(&mut app, 266.);
    assert_eq!(app.a, 0);
    click(&mut app, 498.);
    assert_eq!(app.tabs.len(), 1);
    assert!(click(&mut app, 1042.).contains(&ViewportCommand::Minimized(true)));
    assert!(click(&mut app, 1086.).contains(&ViewportCommand::Maximized(true)));
    assert!(click(&mut app, 1130.).contains(&ViewportCommand::Close));
}

#[test]
fn legacy_board_to_kaze() {
    let tmp = tempfile::tempdir().unwrap();
    let original = tmp.path().join("Estudo.OBO");
    assert!(is_board(&original) && !is_kaze(&original));
    let mut old = Tab::default();
    old.scene.items.push(Arc::new(image_item()));
    save(&old, &original).unwrap();
    let bytes = std::fs::read(&original).unwrap();
    let mut loaded = open(&original).unwrap();
    let copy = loaded.suggested_path();
    assert_eq!(copy, tmp.path().join("Estudo.kaze"));
    assert!(is_kaze(&copy) && is_board(&copy));
    loaded.path = Some(copy.clone());
    assert!(loaded.store(false));
    assert_eq!(std::fs::read(&original).unwrap(), bytes);
    assert_eq!(
        open(&copy).unwrap().scene.items[0]
            .src
            .as_ref()
            .unwrap()
            .bytes()
            .unwrap(),
        include_bytes!("../assets/icon.png")
    );
    assert_eq!(
        Tab::default().suggested_path(),
        PathBuf::from("Untitled.kaze")
    );
}

#[test]
fn aqua_theme_respects_stored_colors() {
    let c = Context::default();
    setup(&c);
    assert!(c.style().visuals.dark_mode);
    assert_eq!(c.style().visuals.selection.stroke.color, AQUA);
    let mut card = Item::new(Kind::Card, Pos2::ZERO, "Teste".into(), 200., 64.);
    assert_eq!(rgb(card.color), AQUA);
    card.color = [143, 29, 63];
    let mut t = Tab::default();
    t.scene.items.push(Arc::new(card));
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("cores.kaze");
    save(&t, &path).unwrap();
    assert_eq!(open(&path).unwrap().scene.items[0].color, [143, 29, 63]);
}

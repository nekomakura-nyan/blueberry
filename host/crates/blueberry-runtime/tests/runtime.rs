use blueberry_runtime::{Permissions, RecordingFs, Runtime, UiCommand};

fn recording_fs() -> RecordingFs {
    let mut fs = RecordingFs::new();
    fs.insert("/apps/clock/data.txt", "hello");
    fs
}

#[test]
fn records_ui_commands() {
    let (mut runtime, ui) =
        Runtime::recording("clock", Permissions::app(), Box::new(RecordingFs::new()));
    runtime
        .run(
            r#"
            ui.title("Clock")
            ui.label("Hello")
            ui.button("Tap", "on_tap")
            ui.toast("saved", 2)
            ui.progress(150)
            ui.list(["a", "b"])
            ui.clear()
            "#,
        )
        .unwrap();

    let commands = &ui.borrow().commands;
    assert_eq!(commands[0], UiCommand::Title("Clock".into()));
    assert_eq!(commands[1], UiCommand::Label("Hello".into()));
    assert_eq!(
        commands[2],
        UiCommand::Button {
            label: "Tap".into(),
            callback: "on_tap".into()
        }
    );
    assert_eq!(
        commands[3],
        UiCommand::Toast {
            message: "saved".into(),
            ttl_seconds: 2
        }
    );
    assert_eq!(commands[4], UiCommand::Progress(100));
    assert_eq!(commands[5], UiCommand::List(vec!["a".into(), "b".into()]));
    assert_eq!(commands[6], UiCommand::Clear);
}

#[test]
fn fs_read_write_and_exists() {
    let (mut runtime, _ui) =
        Runtime::recording("clock", Permissions::app(), Box::new(recording_fs()));

    let report = runtime
        .run(
            r#"
            fs.write("/apps/clock/out.txt", "written")
            return fs.read("/apps/clock/out.txt")
            "#,
        )
        .unwrap();
    assert_eq!(report.value.as_str(), Some("written"));

    let exists = runtime
        .run(r#"return fs.exists("/apps/clock/out.txt")"#)
        .unwrap();
    assert_eq!(exists.value.as_bool(), Some(true));
}

#[test]
fn fs_requires_permission() {
    let (mut runtime, _ui) = Runtime::recording(
        "untrusted",
        Permissions::default(),
        Box::new(RecordingFs::new()),
    );
    let error = runtime
        .run(r#"return fs.read("/apps/untrusted/x")"#)
        .unwrap_err();
    assert!(error.message.contains("permission denied"), "{}", error);
}

#[test]
fn fs_rejects_path_traversal_and_relative_paths() {
    let (mut runtime, _ui) =
        Runtime::recording("clock", Permissions::app(), Box::new(RecordingFs::new()));
    let error = runtime
        .run(r#"return fs.read("/apps/clock/../secret")"#)
        .unwrap_err();
    assert!(error.message.contains("path traversal"), "{}", error);

    let error = runtime
        .run(r#"return fs.read("relative.txt")"#)
        .unwrap_err();
    assert!(error.message.contains("absolute"), "{}", error);
}

#[test]
fn captures_print_and_sys_log_output() {
    let (mut runtime, _ui) =
        Runtime::recording("clock", Permissions::app(), Box::new(RecordingFs::new()));
    let report = runtime.run("print(\"hello\")\nsys.log(\"world\")").unwrap();
    assert_eq!(
        report.output,
        vec!["hello".to_string(), "world".to_string()]
    );
}

#[test]
fn operation_limit_applies_to_packages() {
    let (mut runtime, _ui) =
        Runtime::recording("evil", Permissions::app(), Box::new(RecordingFs::new()));
    runtime.vm_mut().set_max_operations(1_000);
    let error = runtime.run("while true end").unwrap_err();
    assert!(error.message.contains("operation limit"), "{}", error);
}

#[test]
fn run_file_executes_a_script() {
    let path = std::env::temp_dir().join("blueberry_runtime_test_app.be");
    std::fs::write(&path, "ui.title(\"From file\")\nreturn 7").unwrap();
    let (mut runtime, ui) =
        Runtime::recording("filetest", Permissions::app(), Box::new(RecordingFs::new()));
    let report = runtime.run_file(&path).unwrap();
    assert_eq!(report.value.as_int(), Some(7));
    assert_eq!(
        ui.borrow().commands[0],
        UiCommand::Title("From file".into())
    );
    let _ = std::fs::remove_file(path);
}

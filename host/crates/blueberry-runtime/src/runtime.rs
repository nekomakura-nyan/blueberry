use std::cell::RefCell;
use std::rc::Rc;

use berry_sub::{Error, Value, Vm};

use crate::bridge::{FsBridge, RecordingUi, UiBridge, UiCommand};
use crate::permissions::Permissions;

/// The result of running one package.
#[derive(Debug)]
pub struct RunReport {
    pub value: Value,
    pub output: Vec<String>,
}

/// A Berry VM wired to the OS bridges.
pub struct Runtime {
    app_id: String,
    permissions: Permissions,
    vm: Vm,
    ui: Rc<RefCell<Box<dyn UiBridge>>>,
    fs: Rc<RefCell<Box<dyn FsBridge>>>,
}

impl Runtime {
    pub fn new(
        app_id: impl Into<String>,
        permissions: Permissions,
        ui: Box<dyn UiBridge>,
        fs: Box<dyn FsBridge>,
    ) -> Self {
        let ui = Rc::new(RefCell::new(ui));
        let fs = Rc::new(RefCell::new(fs));
        let mut vm = Vm::new();
        register_ui(&mut vm, ui.clone());
        register_fs(&mut vm, fs.clone(), permissions);
        Self {
            app_id: app_id.into(),
            permissions,
            vm,
            ui,
            fs,
        }
    }

    /// Creates a runtime whose UI bridge records commands for assertions.
    pub fn recording(
        app_id: impl Into<String>,
        permissions: Permissions,
        fs: Box<dyn FsBridge>,
    ) -> (Self, Rc<RefCell<RecordingUi>>) {
        let recording = Rc::new(RefCell::new(RecordingUi::default()));
        let ui = Box::new(SharedUi(recording.clone()));
        let runtime = Self::new(app_id, permissions, ui, fs);
        (runtime, recording)
    }

    pub fn run(&mut self, source: &str) -> Result<RunReport, Error> {
        let value = self.vm.eval_source(source)?;
        Ok(RunReport {
            value,
            output: self.vm.take_output(),
        })
    }

    pub fn run_file(&mut self, path: impl AsRef<std::path::Path>) -> Result<RunReport, Error> {
        let source = std::fs::read_to_string(path)
            .map_err(|error| Error::runtime(format!("cannot read file: {error}"), 0, 0))?;
        self.run(&source)
    }

    pub fn app_id(&self) -> &str {
        &self.app_id
    }

    pub fn permissions(&self) -> Permissions {
        self.permissions
    }

    pub fn vm(&self) -> &Vm {
        &self.vm
    }

    pub fn vm_mut(&mut self) -> &mut Vm {
        &mut self.vm
    }

    pub fn ui(&self) -> Rc<RefCell<Box<dyn UiBridge>>> {
        self.ui.clone()
    }

    pub fn fs(&self) -> Rc<RefCell<Box<dyn FsBridge>>> {
        self.fs.clone()
    }
}

/// Wraps a recording bridge so tests can inspect it after a run.
pub struct SharedUi(pub Rc<RefCell<RecordingUi>>);

impl UiBridge for SharedUi {
    fn apply(&mut self, command: UiCommand) {
        self.0.borrow_mut().apply(command);
    }
}

fn register_ui(vm: &mut Vm, ui: Rc<RefCell<Box<dyn UiBridge>>>) {
    let target = ui.clone();
    vm.register_module_fn("ui", "title", move |_, args| {
        let text = arg_str(&args, 0, "ui.title")?;
        target.borrow_mut().apply(UiCommand::Title(text));
        Ok(Value::Nil)
    });

    let target = ui.clone();
    vm.register_module_fn("ui", "label", move |_, args| {
        let text = arg_str(&args, 0, "ui.label")?;
        target.borrow_mut().apply(UiCommand::Label(text));
        Ok(Value::Nil)
    });

    let target = ui.clone();
    vm.register_module_fn("ui", "button", move |_, args| {
        let label = arg_str(&args, 0, "ui.button")?;
        let callback = arg_str(&args, 1, "ui.button")?;
        target
            .borrow_mut()
            .apply(UiCommand::Button { label, callback });
        Ok(Value::Nil)
    });

    let target = ui.clone();
    vm.register_module_fn("ui", "list", move |_, args| {
        let items = arg_string_list(&args, 0, "ui.list")?;
        target.borrow_mut().apply(UiCommand::List(items));
        Ok(Value::Nil)
    });

    let target = ui.clone();
    vm.register_module_fn("ui", "toast", move |_, args| {
        let message = arg_str(&args, 0, "ui.toast")?;
        let ttl = args
            .get(1)
            .and_then(|value| value.as_int())
            .unwrap_or(3)
            .clamp(0, 3600) as u32;
        target.borrow_mut().apply(UiCommand::Toast {
            message,
            ttl_seconds: ttl,
        });
        Ok(Value::Nil)
    });

    let target = ui.clone();
    vm.register_module_fn("ui", "progress", move |_, args| {
        let value = arg_int(&args, 0, "ui.progress")?.clamp(0, 100) as u32;
        target.borrow_mut().apply(UiCommand::Progress(value));
        Ok(Value::Nil)
    });

    let target = ui;
    vm.register_module_fn("ui", "clear", move |_, _| {
        target.borrow_mut().apply(UiCommand::Clear);
        Ok(Value::Nil)
    });
}

fn register_fs(vm: &mut Vm, fs: Rc<RefCell<Box<dyn FsBridge>>>, permissions: Permissions) {
    let target = fs.clone();
    vm.register_module_fn("fs", "read", move |_, args| {
        require_fs(&permissions)?;
        let path = arg_str(&args, 0, "fs.read")?;
        check_app_path(&path)?;
        let data = target
            .borrow_mut()
            .read(&path)
            .map_err(|error| Error::runtime(error, 0, 0))?;
        Ok(Value::str(data))
    });

    let target = fs.clone();
    vm.register_module_fn("fs", "write", move |_, args| {
        require_fs(&permissions)?;
        let path = arg_str(&args, 0, "fs.write")?;
        let data = arg_str(&args, 1, "fs.write")?;
        check_app_path(&path)?;
        target
            .borrow_mut()
            .write(&path, &data)
            .map_err(|error| Error::runtime(error, 0, 0))?;
        Ok(Value::Nil)
    });

    let target = fs.clone();
    vm.register_module_fn("fs", "exists", move |_, args| {
        require_fs(&permissions)?;
        let path = arg_str(&args, 0, "fs.exists")?;
        check_app_path(&path)?;
        let exists = target
            .borrow_mut()
            .exists(&path)
            .map_err(|error| Error::runtime(error, 0, 0))?;
        Ok(Value::Bool(exists))
    });

    let target = fs;
    vm.register_module_fn("fs", "list", move |_, args| {
        require_fs(&permissions)?;
        let path = arg_str(&args, 0, "fs.list")?;
        check_app_path(&path)?;
        let items = target
            .borrow_mut()
            .list(&path)
            .map_err(|error| Error::runtime(error, 0, 0))?;
        Ok(Value::list(items.into_iter().map(Value::str).collect()))
    });
}

fn require_fs(permissions: &Permissions) -> Result<(), Error> {
    if permissions.allows_fs() {
        Ok(())
    } else {
        Err(Error::runtime("permission denied: fs", 0, 0))
    }
}

fn check_app_path(path: &str) -> Result<(), Error> {
    if path.is_empty() {
        return Err(Error::runtime("path must not be empty", 0, 0));
    }
    if !path.starts_with('/') {
        return Err(Error::runtime(
            "package paths must be absolute (start with '/')",
            0,
            0,
        ));
    }
    if path.split('/').any(|part| part == "..") {
        return Err(Error::runtime("path traversal is not allowed", 0, 0));
    }
    if path.contains('\\') {
        return Err(Error::runtime("backslashes are not allowed in paths", 0, 0));
    }
    Ok(())
}

fn arg_str(args: &[Value], index: usize, context: &str) -> Result<String, Error> {
    args.get(index)
        .and_then(|value| value.as_str())
        .map(str::to_string)
        .ok_or_else(|| {
            Error::runtime(
                format!("{context}: expected a string at argument {index}"),
                0,
                0,
            )
        })
}

fn arg_int(args: &[Value], index: usize, context: &str) -> Result<i64, Error> {
    args.get(index)
        .and_then(|value| value.as_int())
        .ok_or_else(|| {
            Error::runtime(
                format!("{context}: expected an integer at argument {index}"),
                0,
                0,
            )
        })
}

fn arg_string_list(args: &[Value], index: usize, context: &str) -> Result<Vec<String>, Error> {
    let list = args
        .get(index)
        .and_then(|value| value.as_list())
        .ok_or_else(|| {
            Error::runtime(
                format!("{context}: expected a list at argument {index}"),
                0,
                0,
            )
        })?;
    let items = list.borrow();
    let mut result = Vec::with_capacity(items.len());
    for item in items.iter() {
        let text = item.as_str().ok_or_else(|| {
            Error::runtime(format!("{context}: list items must be strings"), 0, 0)
        })?;
        result.push(text.to_string());
    }
    Ok(result)
}

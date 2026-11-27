use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use crate::value::Value;

pub struct Env {
    vars: HashMap<String, Value>,
    parent: Option<Rc<RefCell<Env>>>,
}

impl Env {
    pub fn new() -> Rc<RefCell<Env>> {
        Rc::new(RefCell::new(Env {
            vars: HashMap::new(),
            parent: None,
        }))
    }

    pub fn child(parent: &Rc<RefCell<Env>>) -> Rc<RefCell<Env>> {
        Rc::new(RefCell::new(Env {
            vars: HashMap::new(),
            parent: Some(parent.clone()),
        }))
    }

    pub fn define(env: &Rc<RefCell<Env>>, name: impl Into<String>, value: Value) {
        env.borrow_mut().vars.insert(name.into(), value);
    }

    pub fn get_local(env: &Rc<RefCell<Env>>, name: &str) -> Option<Value> {
        env.borrow().vars.get(name).cloned()
    }

    pub fn get(env: &Rc<RefCell<Env>>, name: &str) -> Option<Value> {
        let (found, parent) = {
            let current = env.borrow();
            (current.vars.get(name).cloned(), current.parent.clone())
        };
        found.or_else(|| parent.and_then(|parent| Env::get(&parent, name)))
    }

    pub fn assign(env: &Rc<RefCell<Env>>, name: &str, value: Value) -> bool {
        let parent = {
            let mut current = env.borrow_mut();
            if current.vars.contains_key(name) {
                current.vars.insert(name.to_string(), value);
                return true;
            }
            current.parent.clone()
        };
        parent
            .map(|parent| Env::assign(&parent, name, value))
            .unwrap_or(false)
    }

    pub fn contains_local(env: &Rc<RefCell<Env>>, name: &str) -> bool {
        env.borrow().vars.contains_key(name)
    }
}

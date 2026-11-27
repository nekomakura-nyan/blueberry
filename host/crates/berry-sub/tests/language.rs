use berry_sub::{Error, Value, Vm};

fn eval(source: &str) -> Value {
    let mut vm = Vm::new();
    vm.eval_source(source).expect("script should evaluate")
}

fn eval_err(source: &str) -> Error {
    let mut vm = Vm::new();
    vm.eval_source(source).expect_err("script should fail")
}

#[test]
fn arithmetic_precedence() {
    assert_eq!(eval("return 1 + 2 * 3").as_int(), Some(7));
    assert_eq!(eval("return (1 + 2) * 3").as_int(), Some(9));
    assert_eq!(eval("return 10 - 3 - 2").as_int(), Some(5));
    assert_eq!(eval("return 5 / 2").as_int(), Some(2));
    assert_eq!(eval("return 5.0 / 2").as_f64(), Some(2.5));
    assert_eq!(eval("return 5 % 2").as_int(), Some(1));
    assert_eq!(eval("return -3 + 1").as_int(), Some(-2));
}

#[test]
fn strings_and_concat() {
    assert_eq!(eval(r#"return "a" + "b""#).as_str(), Some("ab"));
    assert_eq!(eval(r#"return "abc"[1]"#).as_str(), Some("b"));
    assert_eq!(eval(r#"return "abc"[-1]"#).as_str(), Some("c"));
    assert_eq!(eval(r#"return size("hello")"#).as_int(), Some(5));
}

#[test]
fn comparisons_and_logic() {
    assert_eq!(eval("return 1 < 2").as_bool(), Some(true));
    assert_eq!(eval("return 2 <= 2").as_bool(), Some(true));
    assert_eq!(eval("return 3 > 4").as_bool(), Some(false));
    assert_eq!(eval("return 1 == 1.0").as_bool(), Some(true));
    assert_eq!(eval(r#"return "a" < "b""#).as_bool(), Some(true));
    assert_eq!(eval("return true && false").as_bool(), Some(false));
    assert_eq!(eval("return false || true").as_bool(), Some(true));
    assert_eq!(eval("return !false").as_bool(), Some(true));
    assert_eq!(eval("return nil || 7").as_int(), Some(7));
    assert_eq!(eval(r#"return false || "x""#).as_str(), Some("x"));
}

#[test]
fn if_elif_else() {
    let source = r#"
        var x = 0
        if 1 > 2
            x = 1
        elif 2 > 1
            x = 2
        else
            x = 3
        end
        return x
    "#;
    assert_eq!(eval(source).as_int(), Some(2));
}

#[test]
fn while_break_continue() {
    let source = r#"
        var i = 0
        var sum = 0
        while i < 5
            i += 1
            if i == 3
                continue
            end
            if i == 5
                break
            end
            sum += i
        end
        return sum
    "#;
    // 1 + 2 + 4 = 7
    assert_eq!(eval(source).as_int(), Some(7));
}

#[test]
fn for_over_list_and_string() {
    let source = r#"
        var sum = 0
        for x : [1, 2, 3, 4]
            sum += x
        end
        return sum
    "#;
    assert_eq!(eval(source).as_int(), Some(10));

    let chars = r#"
        var out = ""
        for ch : "abc"
            out += ch
        end
        return out
    "#;
    assert_eq!(eval(chars).as_str(), Some("abc"));
}

#[test]
fn functions_and_recursion() {
    let source = r#"
        def fact(n)
            if n <= 1
                return 1
            end
            return n * fact(n - 1)
        end
        return fact(5)
    "#;
    assert_eq!(eval(source).as_int(), Some(120));
}

#[test]
fn nested_function_captures_environment() {
    let source = r#"
        def make_adder(n)
            def add(x)
                return x + n
            end
            return add
        end
        var f = make_adder(10)
        return f(5)
    "#;
    assert_eq!(eval(source).as_int(), Some(15));
}

#[test]
fn list_mutation_and_negative_index() {
    let source = r#"
        var a = [1, 2, 3]
        a[0] = 9
        a[-1] = 7
        return a[0] + a[2]
    "#;
    assert_eq!(eval(source).as_int(), Some(16));
}

#[test]
fn map_literal_member_and_index() {
    let source = r#"
        var m = {"x": 1, y: 2}
        m.x = 3
        m["z"] = 4
        return m.x + m.y + m.z
    "#;
    assert_eq!(eval(source).as_int(), Some(9));
}

#[test]
fn print_and_sys_log_capture_output() {
    let mut vm = Vm::new();
    vm.eval_source("print(1, 2)\nsys.log(\"hi\")").unwrap();
    assert_eq!(vm.output(), &["1 2".to_string(), "hi".to_string()]);
}

#[test]
fn native_function_registration() {
    let mut vm = Vm::new();
    vm.register_native("double", |_, args| {
        let value = args.first().and_then(|value| value.as_int()).unwrap_or(0);
        Ok(Value::Int(value * 2))
    });
    let value = vm.eval_source("return double(21)").unwrap();
    assert_eq!(value.as_int(), Some(42));
}

#[test]
fn native_module_registration() {
    let mut vm = Vm::new();
    vm.register_module_fn("test", "add", |_, args| {
        let a = args.first().and_then(|value| value.as_int()).unwrap_or(0);
        let b = args.get(1).and_then(|value| value.as_int()).unwrap_or(0);
        Ok(Value::Int(a + b))
    });
    let value = vm.eval_source("return test.add(2, 3)").unwrap();
    assert_eq!(value.as_int(), Some(5));
}

#[test]
fn operation_limit_stops_infinite_loop() {
    let mut vm = Vm::new();
    vm.set_max_operations(1_000);
    let error = vm.eval_source("while true end").unwrap_err();
    assert!(error.message.contains("operation limit"), "{}", error);
}

#[test]
fn call_depth_limit_stops_recursion() {
    let mut vm = Vm::new();
    vm.set_max_call_depth(16);
    let source = r#"
        def f(n)
            return f(n + 1)
        end
        return f(0)
    "#;
    let error = vm.eval_source(source).unwrap_err();
    assert!(error.message.contains("call depth"), "{}", error);
}

#[test]
fn parse_error_has_location() {
    let error = eval_err("var x =");
    assert!(error.message.contains("parse error"), "{}", error);
    assert_eq!(error.line, 1);
}

#[test]
fn runtime_errors_are_reported() {
    assert!(eval_err("return missing").message.contains("undefined"));
    assert!(eval_err("return 1 / 0")
        .message
        .contains("division by zero"));
    assert!(eval_err("return [1][5]").message.contains("out of range"));
    assert!(eval_err("break").message.contains("outside loop"));
    assert!(eval_err("return 1 + \"a\"").message.contains("cannot add"));
}

#[test]
fn limits_for_strings_and_collections() {
    let mut vm = Vm::new();
    vm.set_max_string_len(4);
    let error = vm.eval_source(r#"return "abcdef""#).unwrap_err();
    assert!(error.message.contains("string length"), "{}", error);

    let mut vm = Vm::new();
    vm.set_max_collection_len(2);
    let error = vm.eval_source("return [1, 2, 3]").unwrap_err();
    assert!(error.message.contains("collection length"), "{}", error);
}

use std::collections::{BTreeMap, BTreeSet};

use loom_compiler::next::syntax::Name;
use loom_compiler::syntax as theirs;
use loom_compiler::syntax::{Expr as Theirs, Location, LoomType, Stmt};
use loom_convert::old::tree::*;
use loom_page::{BinaryOp, UnaryOp, Value as Known};

fn nowhere() -> Location {
    Location::default()
}

fn texts(names: &[Name]) -> Vec<String> {
    names.iter().map(|name| name.text.clone()).collect()
}

fn boxed(e: &Expr) -> Box<Theirs> {
    Box::new(expr(e))
}

pub fn lowered(file: &File) -> theirs::FileAst {
    let mut out = theirs::FileAst::default();
    for item in &file.items {
        match item {
            Item::Library(name) => _ = out.imports.insert(name.text.clone()),
            Item::Import { path, alias, .. } => out.module_imports.push(theirs::ModuleImport {
                path: path.text.clone(),
                alias: alias.as_ref().map(|name| name.text.clone()),
                loc: nowhere(),
            }),
            Item::Title { text, .. } => out.title = text.text.clone(),
            Item::Meta { name, value, .. } => {
                out.meta.push(theirs::Meta { key: name.text.clone(), value: expr(value), loc: nowhere() });
            }
            Item::Type(item) => _ = out.types.insert(item.name.text.clone(), declared(item)),
            Item::State(item) => state(&mut out, item),
            Item::Handler(item) => out.handlers.push(theirs::Handler {
                name: item.name.text.clone(),
                params: texts(&item.names),
                body: statements(&item.body),
                exclusive: item.is_exclusive,
                loc: nowhere(),
            }),
            Item::Function(item) => function(&mut out, item),
            Item::Component(item) => {
                let params = item.parameters.iter().map(|p| (p.name.text.clone(), p.default.as_ref().map(expr)));
                let component = theirs::Component {
                    name: item.name.text.clone(),
                    params: params.collect(),
                    body: views(&item.views),
                    param_types: annotations(&item.parameters),
                };
                out.components.insert(item.name.text.clone(), component);
            }
            Item::Shader { name, source, .. } => out.shaders.push(theirs::Shader {
                name: name.text.clone(),
                source: source.text.clone(),
                loc: nowhere(),
            }),
            Item::Asset { kind, name, arguments, .. } => {
                let args =
                    arguments.iter().map(|a| (a.label.as_ref().map(|l| l.text.clone()), expr(a.expr().unwrap())));
                let asset = theirs::Asset {
                    keyword: kind.text.clone(),
                    name: name.text.clone(),
                    args: args.collect(),
                    loc: nowhere(),
                };
                if kind.text == "voxels" { out.voxels.push(asset) } else { out.game_assets.push(asset) }
            }
            Item::View(item) => out.roots.push(view(item)),
        }
    }
    out
}

fn state(out: &mut theirs::FileAst, item: &State) {
    if item.word == Word::Let {
        out.constant_names.insert(item.name.text.clone());
    }
    if let Some(declared) = &item.ty {
        out.state_types.insert(item.name.text.clone(), ty(declared));
    }
    out.state.push((item.name.text.clone(), expr(&item.first), nowhere()));
    if let Some(Theirs::Call(call, args, loc)) = item.source.as_ref().map(expr) {
        out.sources.push(theirs::Source { slot: item.name.text.clone(), call, args, loc });
    }
}

fn annotations(parameters: &[Parameter]) -> BTreeMap<String, LoomType> {
    parameters.iter().filter_map(|p| Some((p.name.text.clone(), ty(p.ty.as_ref()?)))).collect()
}

fn function(out: &mut theirs::FileAst, item: &Function) {
    let name = item.name.text.clone();
    let parameters = annotations(&item.parameters);
    if !parameters.is_empty() || item.result.is_some() || !item.generics.is_empty() {
        let result = item.result.as_ref().map(ty);
        let generics = texts(&item.generics).into_iter().collect();
        out.function_types.insert(name.clone(), theirs::FunctionTypes { parameters, result, generics });
    }
    let params = item.parameters.iter().map(|p| p.name.text.clone()).collect();
    let pure = |body, out: &mut theirs::FileAst| {
        out.functions.push(theirs::PureFunction { name: name.clone(), params, body, loc: nowhere() })
    };
    match &item.body {
        Body::Value(value) => pure(expr(value), out),
        Body::Block { lets, value } => {
            pure(expr(value), out);
            if !lets.is_empty() {
                let lets = lets.iter().map(|l| theirs::PureBinding {
                    name: l.name.text.clone(),
                    declared: l.ty.as_ref().map(ty),
                    value: expr(&l.value),
                    loc: nowhere(),
                });
                out.func_bindings.insert(name, lets.collect());
            }
        }
        Body::Actions(body) => {
            let params = item.parameters.iter().map(|p| p.name.text.clone()).collect();
            let action = theirs::ActionFunction {
                name: name.clone(),
                params,
                body: statements(body),
                is_async: item.waits,
                loc: nowhere(),
            };
            out.action_functions.insert(name, action);
        }
    }
}

fn declared(item: &Type) -> theirs::TypeDeclaration {
    let mut payloads = BTreeMap::new();
    let mut ordered_cases = Vec::new();
    let shape = match &item.shape {
        Shape::Record(fields) => {
            theirs::TypeShape::Record(fields.iter().map(|(name, t)| (name.text.clone(), ty(t))).collect())
        }
        Shape::Enum(cases) => {
            ordered_cases = cases.iter().map(|(name, _)| name.text.clone()).collect();
            payloads = cases.iter().filter_map(|(name, t)| Some((name.text.clone(), ty(t.as_ref()?)))).collect();
            theirs::TypeShape::Enumeration(ordered_cases.iter().cloned().collect::<BTreeSet<_>>())
        }
    };
    theirs::TypeDeclaration { shape, loc: nowhere(), payloads, ordered_cases }
}

fn ty(t: &TypeName) -> LoomType {
    match &t.kind {
        TypeKind::Named { file: None, name } => LoomType::Named(name.text.clone()),
        TypeKind::Named { file: Some(file), name } => LoomType::Named(format!("{}.{}", file.text, name.text)),
        TypeKind::List(of) => LoomType::List(Box::new(ty(of))),
        TypeKind::Dictionary(key, value) => LoomType::Dictionary(Box::new(ty(key)), Box::new(ty(value))),
        TypeKind::Optional(of) => LoomType::Optional(Box::new(ty(of))),
    }
}

fn views(all: &[View]) -> Vec<theirs::View> {
    all.iter().map(view).collect()
}

fn view(it: &View) -> theirs::View {
    match it {
        View::Call(call) => theirs::View::Call {
            name: match &call.file {
                Some(file) => format!("{}.{}", file.text, call.name.text),
                None => call.name.text.clone(),
            },
            args: arguments(&call.arguments),
            children: call.views.as_deref().map(views),
            trailing_action: call.action.as_deref().map(statements),
            modifiers: modifiers(&call.modifiers),
            loc: nowhere(),
        },
        View::If(it) => theirs::View::Conditional(
            expr(&it.condition),
            views(&it.then),
            it.otherwise.as_ref().map(|otherwise| views(&otherwise.body)),
        ),
        View::For(it) => theirs::View::ForEach {
            item: it.item.text.clone(),
            index: it.index.as_ref().map(|name| name.text.clone()),
            items: expr(&it.list),
            key: it.key.as_ref().map(expr),
            body: views(&it.views),
            modifiers: modifiers(&it.modifiers),
            loc: nowhere(),
        },
        View::Let(it) => theirs::View::Local(it.name.text.clone(), expr(&it.value), nowhere(), it.ty.as_ref().map(ty)),
        View::Content(_) => theirs::View::Content,
        View::Slot(it) => theirs::View::Slot(
            it.name.text.clone(),
            it.arguments.iter().map(expr).collect(),
            it.views.as_deref().map(views),
            nowhere(),
        ),
    }
}

fn arguments(all: &[Argument]) -> Vec<theirs::Arg> {
    let argument = |a: &Argument| theirs::Arg {
        label: a.label.as_ref().map(|name| name.text.clone()),
        value: match &a.value {
            Value::Expr(value) => theirs::ArgValue::Expr(expr(value)),
            Value::Actions(body, _) => theirs::ArgValue::Action(statements(body)),
        },
    };
    all.iter().map(argument).collect()
}

fn modifiers(all: &[Modifier]) -> Vec<theirs::Modifier> {
    let modifier = |m: &Modifier| theirs::Modifier {
        name: m.name.text.clone(),
        args: arguments(&m.arguments),
        loc: nowhere(),
        views: m.views.as_deref().map(views),
    };
    all.iter().map(modifier).collect()
}

fn statements(all: &[Statement]) -> Vec<Stmt> {
    all.iter().map(statement).collect()
}

fn read(target: &Target) -> Theirs {
    let mut e = Theirs::Ident(target.name.text.clone(), nowhere());
    if let Some(index) = &target.index {
        e = Theirs::Index(Box::new(e), boxed(index));
    }
    if let Some(field) = &target.field {
        e = Theirs::Field(Box::new(e), field.text.clone(), Some(nowhere()));
    }
    e
}

fn store(target: &Target, value: Theirs) -> Stmt {
    let name = target.name.text.clone();
    match (&target.index, &target.field) {
        (None, None) => Stmt::Assign(name, value, nowhere()),
        (Some(i), None) => Stmt::SetIndex(name, expr(i), value, nowhere()),
        (Some(i), Some(f)) => Stmt::SetField(name, expr(i), f.text.clone(), value, nowhere()),
        (None, Some(f)) => Stmt::SetField(name, Theirs::Literal(Known::Null), f.text.clone(), value, nowhere()),
    }
}

fn binary(op: BinaryOp, a: Theirs, b: Theirs) -> Theirs {
    Theirs::Binary(op, Box::new(a), Box::new(b))
}

fn changed(target: &Target, change: &Change) -> Stmt {
    let is_simple = target.index.is_none() && target.field.is_none();
    let name = target.name.text.clone();
    let of = read(target);
    match change {
        Change::Set(value) => store(target, expr(value)),
        Change::By(op, value) if is_simple => Stmt::Compound(name, *op, expr(value), nowhere()),
        Change::By(op, value) => store(target, binary(*op, of, expr(value))),
        Change::Toggle if is_simple => Stmt::Toggle(name, nowhere()),
        Change::Toggle => store(target, Theirs::Unary(UnaryOp::Not, Box::new(of))),
        Change::Append(value) if is_simple => Stmt::Append(name, expr(value), nowhere()),
        Change::Append(value) => {
            let known = binary(BinaryOp::Coalesce, of.clone(), Theirs::List(Vec::new()));
            let added = binary(BinaryOp::Add, known, Theirs::List(vec![expr(value)]));
            store(target, binary(BinaryOp::Coalesce, added, of))
        }
        Change::Remove(at) if is_simple => Stmt::Remove(name, expr(at), nowhere()),
        Change::Remove(at) => store(target, Theirs::Call("removeAt".into(), vec![of, expr(at)], nowhere())),
        Change::Move(from, to) => {
            store(target, Theirs::Call("#moveAt".into(), vec![of, expr(from), expr(to)], nowhere()))
        }
    }
}

fn statement(it: &Statement) -> Stmt {
    match it {
        Statement::Change { target, change, .. } => changed(target, change),
        Statement::Cancel { name, .. } => Stmt::CancelTimer(name.text.clone(), nowhere()),
        Statement::Emit { name, arguments, .. } => {
            Stmt::Emit(name.text.clone(), arguments.iter().map(expr).collect(), nowhere())
        }
        Statement::Animate { seconds, body, .. } => Stmt::Animate(seconds.unwrap_or(0.25), statements(body)),
        Statement::Timer { into, timer, .. } => Stmt::Timer {
            kind: timer.kind,
            key: timer.key.as_ref().map(expr),
            delay: expr(&timer.seconds),
            binding: match into {
                Into::Nothing => theirs::TimerBinding::Discard,
                Into::Local(word, name) => {
                    theirs::TimerBinding::Local { name: name.text.clone(), mutable: *word == Word::Var }
                }
                Into::State(name) => theirs::TimerBinding::Assign(name.text.clone()),
            },
            body: statements(&timer.body),
            loc: nowhere(),
        },
        Statement::If(it) => Stmt::IfElse(
            expr(&it.condition),
            statements(&it.then),
            it.otherwise.as_ref().map(|otherwise| statements(&otherwise.body)).unwrap_or_default(),
        ),
        Statement::Call(call) => match expr(call) {
            Theirs::Await { name, args, timeout, loc } => {
                Stmt::Await { name, args, timeout: timeout.map(|timeout| *timeout), loc }
            }
            Theirs::Call(name, args, loc) if name.contains('.') => Stmt::Host(name, args, loc),
            Theirs::Call(name, args, loc) => Stmt::CallAction { name, args, loc },
            other => panic!("{other:?}"),
        },
        Statement::Local(it) => Stmt::Local {
            name: it.name.text.clone(),
            value: expr(&it.value),
            mutable: it.word == Word::Var,
            loc: nowhere(),
            declared: it.ty.as_ref().map(ty),
        },
        Statement::For { item, index, list, body, .. } => Stmt::ForEach {
            item: item.text.clone(),
            index: index.as_ref().map(|name| name.text.clone()),
            items: expr(list),
            body: statements(body),
            loc: nowhere(),
        },
        Statement::Try { body, error, catch, .. } => Stmt::TryCatch {
            body: statements(body),
            error: error.as_ref().map(|name| name.text.clone()),
            catch_body: statements(catch),
            loc: nowhere(),
        },
        Statement::Return { value, .. } => Stmt::Return(value.as_ref().map(expr), nowhere()),
    }
}

fn values(all: &[Argument]) -> Vec<Theirs> {
    all.iter().map(|argument| expr(argument.expr().unwrap())).collect()
}

fn text(value: &str) -> Theirs {
    Theirs::Literal(Known::string(value))
}

fn record(entries: &[Entry]) -> Theirs {
    let mut parts = Vec::new();
    let mut fields = Vec::new();
    let mut has_spread = false;
    for entry in entries {
        match entry {
            Entry::Field { name, value } => fields.push((name.text.clone(), expr(value))),
            Entry::Spread(value) => {
                has_spread = true;
                if !fields.is_empty() {
                    parts.push(Theirs::Record(std::mem::take(&mut fields)));
                }
                parts.push(expr(value));
            }
        }
    }
    if !has_spread {
        return Theirs::Record(fields);
    }
    if !fields.is_empty() {
        parts.push(Theirs::Record(fields));
    }
    Theirs::Call("mergeRecord".into(), parts, nowhere())
}

fn call(path: &[Name], arguments: &[Argument]) -> Theirs {
    let name = texts(path).join(".");
    let mut args = values(arguments);
    if (name == "color" || name == "colour") && arguments.iter().any(|a| a.label.is_some()) {
        let order = |a: &Argument| match a.label.as_ref().map(|name| name.text.as_str()) {
            None => 0,
            Some("light") => 1,
            Some("dark") => 2,
            _ => 3,
        };
        let mut sorted: Vec<&Argument> = arguments.iter().collect();
        sorted.sort_by_key(|a| order(a));
        args = sorted.into_iter().map(|a| expr(a.expr().unwrap())).collect();
    }
    Theirs::Call(name, args, nowhere())
}

fn expr(e: &Expr) -> Theirs {
    match &e.kind {
        ExprKind::Nil => Theirs::Literal(Known::Null),
        ExprKind::Bool(value) => Theirs::Literal(Known::Bool(*value)),
        ExprKind::Infinity => text("infinity"),
        ExprKind::Number(value, true) => Theirs::Literal(Known::Int(*value as i64)),
        ExprKind::Number(value, false) => Theirs::Literal(Known::Double(*value)),
        ExprKind::Percent(value) | ExprKind::Text(value) | ExprKind::Raw(value) => text(value),
        ExprKind::Pixels(value) => {
            Theirs::Call(theirs::PX_CALL.into(), vec![Theirs::Literal(Known::Double(*value))], nowhere())
        }
        ExprKind::Joined(pieces) => Theirs::Interpolation(
            pieces
                .iter()
                .map(|piece| match piece {
                    Piece::Text(value) => text(value),
                    Piece::Value(value) => expr(value),
                })
                .collect(),
        ),
        ExprKind::Name(name) => Theirs::Ident(name.clone(), nowhere()),
        ExprKind::Binding(name) => Theirs::Binding(name.text.clone(), nowhere()),
        ExprKind::Case(name, None) => Theirs::EnumCase(name.text.clone()),
        ExprKind::Case(name, Some(arguments)) => {
            let mut fields = vec![("case".to_owned(), text(&name.text))];
            let mut position = 0;
            for argument in arguments {
                let key = argument.label.as_ref().map(|label| label.text.clone()).unwrap_or_else(|| {
                    position += 1;
                    format!("_{}", position - 1)
                });
                fields.push((key, expr(argument.expr().unwrap())));
            }
            Theirs::Record(fields)
        }
        ExprKind::List(items) => Theirs::List(items.iter().map(expr).collect()),
        ExprKind::Record(entries) => record(entries),
        ExprKind::Unary(op, of) => Theirs::Unary(*op, boxed(of)),
        ExprKind::Binary(op, a, b) => binary(*op, expr(a), expr(b)),
        ExprKind::Choose(condition, then, otherwise) => {
            Theirs::Ternary(boxed(condition), boxed(then), boxed(otherwise))
        }
        ExprKind::Field { of, name, .. } => Theirs::Field(boxed(of), name.text.clone(), Some(nowhere())),
        ExprKind::Index(of, at) => Theirs::Index(boxed(of), boxed(at)),
        ExprKind::Call { path, arguments } => call(path, arguments),
        ExprKind::Method { of, name, arguments } => {
            let args = std::iter::once(expr(of)).chain(values(arguments)).collect();
            Theirs::Call(name.text.clone(), args, nowhere())
        }
        ExprKind::Lambda(names, body) => Theirs::Lambda(texts(names), boxed(body), nowhere()),
        ExprKind::Await { timeout, call } => {
            let Theirs::Call(name, args, loc) = expr(call) else { panic!() };
            Theirs::Await { name, args, timeout: timeout.as_deref().map(boxed), loc }
        }
    }
}

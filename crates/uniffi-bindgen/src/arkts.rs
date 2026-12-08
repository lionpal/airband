//! The ArkTS (HarmonyOS) module, written from the same interface the Swift and Kotlin modules are.
//!
//! UniFFI has no ArkTS generator of its own, so this writes two files that meet in the middle:
//! - `airband_radio.ets`: every record, enum and object of the interface as ArkTS classes, the readers and
//!   writers of UniFFI's byte format for each, and the calls, each named by a number;
//! - `ffi.rs`: the native side, compiled into `crates/airband-ohos`, which calls the core's own exported C
//!   functions by that number and answers the core's calls on the host's traits (its vtables) by handing them to
//!   ArkTS.
//!
//! Only what the C layer carries crosses into ArkTS: numbers and byte buffers. Everything above that (strings,
//! records, enums) is read and written in ArkTS, from the same byte format the other languages read.
//!
//! `uniffi-bindgen arkts <library> <out-dir> [--native Trait.method,...]`: a method named with `--native` is
//! answered by `crate::native` in Rust (the microphone, the speaker, the vault) and never reaches ArkTS.

use anyhow::{Context, Result, bail};
use camino::Utf8Path;
use heck::{ToLowerCamelCase, ToSnakeCase};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use uniffi_bindgen::interface::{
    AsType, ComponentInterface, Enum, FfiFunction, FfiType, Method, Object, Record, Type,
};
use uniffi_bindgen::{BindgenLoader, BindgenPaths, GlobalConfig};

// a build tool writing generated source, never his files: none of airband_io's keeping applies
#[allow(clippy::disallowed_methods)]
pub fn main(args: &[String]) -> Result<()> {
    let (Some(library), Some(out)) = (args.first(), args.get(1)) else {
        bail!("usage: uniffi-bindgen arkts <library> <out-dir> [--native Trait.method,...]");
    };
    let mut native = BTreeSet::new();
    let mut rest = args[2..].iter();
    while let Some(a) = rest.next() {
        match a.as_str() {
            "--native" => native.extend(
                rest.next()
                    .context("--native needs a list")?
                    .split(',')
                    .map(str::to_string),
            ),
            other => bail!("unknown argument {other}"),
        }
    }
    let loader = BindgenLoader::new(BindgenPaths::default(), GlobalConfig::default());
    let metadata = loader.load_metadata(Utf8Path::new(library))?;
    let mut cis = loader.load_cis(metadata)?;
    for ci in &mut cis {
        ci.derive_ffi_funcs()?;
    }
    let all = cis.clone();
    for ci in &mut cis {
        ci.set_all_component_interfaces(all.clone());
    }
    let generated = Gen::new(&cis, native).generate()?;
    let out = Utf8Path::new(out);
    std::fs::create_dir_all(out)?;
    std::fs::write(out.join("airband_radio.ets"), generated.ets)?;
    std::fs::write(out.join("ffi.rs"), generated.rust)?;
    Ok(())
}

struct Generated {
    ets: String,
    rust: String,
}

/// One call ArkTS makes into the core: its C function, by number.
struct Call {
    ffi: FfiFunction,
}

struct Gen<'a> {
    cis: &'a [ComponentInterface],
    native: BTreeSet<String>,
    calls: Vec<Call>,
    call_ids: BTreeMap<String, usize>,
    /// The host's methods the core calls, by number: (trait, method index in its vtable).
    callbacks: Vec<(String, usize)>,
}

const RESERVED: &[&str] = &[
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "default",
    "delete",
    "do",
    "else",
    "enum",
    "export",
    "extends",
    "false",
    "finally",
    "for",
    "function",
    "if",
    "import",
    "in",
    "instanceof",
    "new",
    "null",
    "return",
    "super",
    "switch",
    "this",
    "throw",
    "true",
    "try",
    "typeof",
    "var",
    "void",
    "while",
    "with",
    "as",
    "implements",
    "interface",
    "let",
    "package",
    "private",
    "protected",
    "public",
    "static",
    "yield",
    "any",
    "boolean",
    "constructor",
    "declare",
    "get",
    "module",
    "require",
    "number",
    "set",
    "string",
    "symbol",
    "type",
    "from",
    "of",
    "async",
    "await",
    "struct",
    "object",
];

fn ident(name: &str) -> String {
    let n = name.to_lower_camel_case();
    if RESERVED.contains(&n.as_str()) {
        format!("{n}_")
    } else {
        n
    }
}

fn field_name(name: &str, i: usize) -> String {
    if name.is_empty() || name.chars().all(|c| c.is_ascii_digit()) {
        format!("v{i}")
    } else {
        ident(name)
    }
}

/// The name of an error enum's ArkTS exception, as Kotlin names it: RadioError is thrown as RadioException.
fn exception_name(name: &str) -> String {
    match name.strip_suffix("Error") {
        Some(stem) => format!("{stem}Exception"),
        None => format!("{name}Exception"),
    }
}

impl<'a> Gen<'a> {
    fn new(cis: &'a [ComponentInterface], native: BTreeSet<String>) -> Self {
        Gen {
            cis,
            native,
            calls: Vec::new(),
            call_ids: BTreeMap::new(),
            callbacks: Vec::new(),
        }
    }

    fn call_id(&mut self, f: &FfiFunction) -> usize {
        if let Some(id) = self.call_ids.get(f.name()) {
            return *id;
        }
        let id = self.calls.len();
        self.calls.push(Call { ffi: f.clone() });
        self.call_ids.insert(f.name().to_string(), id);
        id
    }

    fn records(&self) -> Vec<&'a Record> {
        self.cis
            .iter()
            .flat_map(|ci| ci.record_definitions())
            .collect()
    }
    fn enums(&self) -> Vec<(&'a ComponentInterface, &'a Enum)> {
        self.cis
            .iter()
            .flat_map(|ci| ci.enum_definitions().iter().map(move |e| (ci, e)))
            .collect()
    }
    fn objects(&self) -> Vec<&'a Object> {
        self.cis
            .iter()
            .flat_map(|ci| ci.object_definitions())
            .collect()
    }
    fn is_error(&self, name: &str) -> bool {
        self.cis.iter().any(|ci| ci.is_name_used_as_error(name))
    }

    // ---- ArkTS names of types, and the names of their readers and writers

    fn ts_type(&self, t: &Type) -> String {
        match t {
            Type::UInt8
            | Type::Int8
            | Type::UInt16
            | Type::Int16
            | Type::UInt32
            | Type::Int32
            | Type::UInt64
            | Type::Int64
            | Type::Float32
            | Type::Float64 => "number".into(),
            Type::Boolean => "boolean".into(),
            Type::String => "string".into(),
            Type::Bytes => "Uint8Array".into(),
            Type::Optional { inner_type } => format!("{} | null", self.ts_type(inner_type)),
            Type::Sequence { inner_type } => format!("Array<{}>", self.ts_type(inner_type)),
            Type::Map {
                key_type,
                value_type,
            } => format!(
                "Map<{}, {}>",
                self.ts_type(key_type),
                self.ts_type(value_type)
            ),
            Type::Record { name, .. }
            | Type::Enum { name, .. }
            | Type::Object { name, .. }
            | Type::CallbackInterface { name, .. } => name.clone(),
            other => unimplemented!("type {other:?}"),
        }
    }

    fn conv(&self, t: &Type) -> String {
        match t {
            Type::UInt8 => "U8".into(),
            Type::Int8 => "I8".into(),
            Type::UInt16 => "U16".into(),
            Type::Int16 => "I16".into(),
            Type::UInt32 => "U32".into(),
            Type::Int32 => "I32".into(),
            Type::UInt64 => "U64".into(),
            Type::Int64 => "I64".into(),
            Type::Float32 => "F32".into(),
            Type::Float64 => "F64".into(),
            Type::Boolean => "Bool".into(),
            Type::String => "Str".into(),
            Type::Bytes => "Bytes".into(),
            Type::Optional { inner_type } => format!("Opt{}", self.conv(inner_type)),
            Type::Sequence { inner_type } => format!("Seq{}", self.conv(inner_type)),
            Type::Map {
                key_type,
                value_type,
            } => format!("Map{}{}", self.conv(key_type), self.conv(value_type)),
            Type::Record { name, .. }
            | Type::Enum { name, .. }
            | Type::Object { name, .. }
            | Type::CallbackInterface { name, .. } => name.clone(),
            other => unimplemented!("type {other:?}"),
        }
    }

    /// Every type the interface names, compound ones included, once.
    fn all_types(&self) -> Vec<Type> {
        let mut seen = BTreeMap::new();
        let add = |t: &Type, seen: &mut BTreeMap<String, Type>| {
            seen.entry(self.conv(t)).or_insert_with(|| t.clone());
        };
        for ci in self.cis {
            for t in ci.iter_local_types().chain(ci.iter_external_types()) {
                for inner in t.iter_types() {
                    add(inner, &mut seen);
                }
            }
        }
        seen.into_values().collect()
    }

    // ---- lowering an argument and lifting a result at the C layer

    /// ArkTS that turns `v` (of type `t`) into what the C function takes: a number or an ArrayBuffer.
    fn lower(&self, t: &Type, v: &str) -> String {
        match t {
            Type::UInt8
            | Type::Int8
            | Type::UInt16
            | Type::Int16
            | Type::UInt32
            | Type::Int32
            | Type::UInt64
            | Type::Int64
            | Type::Float32
            | Type::Float64 => v.to_string(),
            Type::Boolean => format!("({v} ? 1 : 0)"),
            Type::String => format!("strBuf({v})"),
            Type::Object { name, .. } | Type::CallbackInterface { name, .. } => {
                format!("lower{name}({v})")
            }
            _ => format!("bufOf((w: Writer) => {{ w{}(w, {v}); }})", self.conv(t)),
        }
    }

    /// ArkTS that turns what the C function gave (`v`: number | ArrayBuffer | undefined) into type `t`.
    fn lift(&self, t: &Type, v: &str) -> String {
        match t {
            Type::UInt8
            | Type::Int8
            | Type::UInt16
            | Type::Int16
            | Type::UInt32
            | Type::Int32
            | Type::UInt64
            | Type::Int64
            | Type::Float32
            | Type::Float64 => format!("({v} as number)"),
            Type::Boolean => format!("(({v} as number) != 0)"),
            Type::String => format!("strOf({v} as ArrayBuffer)"),
            Type::Object { name, .. } | Type::CallbackInterface { name, .. } => {
                format!("lift{name}({v} as number)")
            }
            _ => format!("r{}(new Reader({v} as ArrayBuffer))", self.conv(t)),
        }
    }

    fn generate(mut self) -> Result<Generated> {
        let mut ts = String::new();
        ts.push_str(ETS_HEADER);

        // records
        for r in self.records() {
            self.write_record(&mut ts, r);
        }
        // enums
        for (_, e) in self.enums() {
            self.write_enum(&mut ts, e);
        }
        // objects (Rust ones, and the host's traits)
        let objects = self.objects();
        for o in &objects {
            self.write_object(&mut ts, o)?;
        }
        // top-level functions
        for ci in self.cis {
            for f in ci.function_definitions() {
                let id = self.call_id(f.ffi_func());
                let args: Vec<String> = f
                    .arguments()
                    .iter()
                    .map(|a| format!("{}: {}", ident(a.name()), self.ts_type(&a.as_type())))
                    .collect();
                let lowered: Vec<String> = f
                    .arguments()
                    .iter()
                    .map(|a| self.lower(&a.as_type(), &ident(a.name())))
                    .collect();
                let ret = f
                    .return_type()
                    .map(|t| self.ts_type(t))
                    .unwrap_or_else(|| "void".into());
                write_doc(&mut ts, f.docstring(), "");
                let _ = writeln!(
                    ts,
                    "export function {}({}): {ret} {{",
                    ident(f.name()),
                    args.join(", ")
                );
                self.write_call_body(
                    &mut ts,
                    id,
                    &lowered,
                    f.return_type(),
                    f.throws_type(),
                    "  ",
                    false,
                );
                ts.push_str("}\n\n");
            }
        }
        // readers and writers
        for t in self.all_types() {
            self.write_converter(&mut ts, &t);
        }
        // the host's methods the core calls
        self.write_dispatch(&mut ts, &objects);

        let rust = self.write_rust(&objects)?;
        Ok(Generated { ets: ts, rust })
    }

    #[allow(clippy::too_many_arguments)]
    fn write_call_body(
        &self,
        ts: &mut String,
        id: usize,
        lowered: &[String],
        ret: Option<&Type>,
        throws: Option<&Type>,
        pad: &str,
        awaited: bool,
    ) {
        let err = match throws {
            Some(t) => format!(
                "(b: ArrayBuffer): Error => new {}(r{}(new Reader(b)))",
                exception_name(&self.conv(t)),
                self.conv(t)
            ),
            None => "null".into(),
        };
        let call = if awaited {
            format!("await rustCallAsync({id}, [{}], {err})", lowered.join(", "))
        } else {
            format!("rustCall({id}, [{}], {err})", lowered.join(", "))
        };
        match ret {
            Some(t) => {
                let _ = writeln!(ts, "{pad}const res = {call};");
                let _ = writeln!(ts, "{pad}return {};", self.lift(t, "res"));
            }
            None => {
                let _ = writeln!(ts, "{pad}{call};");
            }
        }
    }

    fn write_record(&self, ts: &mut String, r: &Record) {
        write_doc(ts, r.docstring(), "");
        let _ = writeln!(ts, "export class {} {{", r.name());
        let fields: Vec<(String, String)> = r
            .fields()
            .iter()
            .enumerate()
            .map(|(i, f)| (field_name(f.name(), i), self.ts_type(&f.as_type())))
            .collect();
        for (f, field) in fields.iter().zip(r.fields()) {
            write_doc(ts, field.docstring(), "  ");
            let _ = writeln!(ts, "  {}: {};", f.0, f.1);
        }
        let params: Vec<String> = fields.iter().map(|(n, t)| format!("{n}: {t}")).collect();
        let _ = writeln!(ts, "  constructor({}) {{", params.join(", "));
        for (n, _) in &fields {
            let _ = writeln!(ts, "    this.{n} = {n};");
        }
        ts.push_str("  }\n}\n\n");
        let _ = writeln!(ts, "function r{}(r: Reader): {} {{", r.name(), r.name());
        let reads: Vec<String> = r
            .fields()
            .iter()
            .map(|f| format!("r{}(r)", self.conv(&f.as_type())))
            .collect();
        let _ = writeln!(ts, "  return new {}({});\n}}", r.name(), reads.join(", "));
        let _ = writeln!(
            ts,
            "function w{}(w: Writer, v: {}): void {{",
            r.name(),
            r.name()
        );
        for (i, f) in r.fields().iter().enumerate() {
            let _ = writeln!(
                ts,
                "  w{}(w, v.{});",
                self.conv(&f.as_type()),
                field_name(f.name(), i)
            );
        }
        ts.push_str("}\n\n");
    }

    fn write_enum(&self, ts: &mut String, e: &Enum) {
        let name = e.name();
        write_doc(ts, e.docstring(), "");
        if !e.contains_variant_fields() {
            let _ = writeln!(ts, "export enum {name} {{");
            for (i, v) in e.variants().iter().enumerate() {
                write_doc(ts, v.docstring(), "  ");
                let _ = writeln!(ts, "  {} = {i},", v.name());
            }
            ts.push_str("}\n\n");
            let _ = writeln!(ts, "function r{name}(r: Reader): {name} {{");
            let _ = writeln!(ts, "  const i = r.i32();");
            for (i, v) in e.variants().iter().enumerate() {
                let _ = writeln!(
                    ts,
                    "  if (i == {}) {{ return {name}.{}; }}",
                    i + 1,
                    v.name()
                );
            }
            let _ = writeln!(ts, "  throw new Error('{name}: no variant ' + i);\n}}");
            let _ = writeln!(ts, "function w{name}(w: Writer, v: {name}): void {{");
            for (i, v) in e.variants().iter().enumerate() {
                let _ = writeln!(
                    ts,
                    "  if (v === {name}.{}) {{ w.i32({}); return; }}",
                    v.name(),
                    i + 1
                );
            }
            ts.push_str("}\n\n");
        } else {
            let _ = writeln!(ts, "export abstract class {name} {{\n}}\n");
            for v in e.variants() {
                let class = format!("{name}_{}", v.name());
                write_doc(ts, v.docstring(), "");
                let _ = writeln!(ts, "export class {class} extends {name} {{");
                let fields: Vec<(String, String)> = v
                    .fields()
                    .iter()
                    .enumerate()
                    .map(|(i, f)| (field_name(f.name(), i), self.ts_type(&f.as_type())))
                    .collect();
                for (f, field) in fields.iter().zip(v.fields()) {
                    write_doc(ts, field.docstring(), "  ");
                    let _ = writeln!(ts, "  {}: {};", f.0, f.1);
                }
                let params: Vec<String> = fields.iter().map(|(n, t)| format!("{n}: {t}")).collect();
                let _ = writeln!(ts, "  constructor({}) {{\n    super();", params.join(", "));
                for (n, _) in &fields {
                    let _ = writeln!(ts, "    this.{n} = {n};");
                }
                ts.push_str("  }\n}\n\n");
            }
            let _ = writeln!(ts, "function r{name}(r: Reader): {name} {{");
            let _ = writeln!(ts, "  const i = r.i32();");
            for (i, v) in e.variants().iter().enumerate() {
                let reads: Vec<String> = v
                    .fields()
                    .iter()
                    .map(|f| format!("r{}(r)", self.conv(&f.as_type())))
                    .collect();
                let _ = writeln!(
                    ts,
                    "  if (i == {}) {{ return new {name}_{}({}); }}",
                    i + 1,
                    v.name(),
                    reads.join(", ")
                );
            }
            let _ = writeln!(ts, "  throw new Error('{name}: no variant ' + i);\n}}");
            let _ = writeln!(ts, "function w{name}(w: Writer, v: {name}): void {{");
            for (i, v) in e.variants().iter().enumerate() {
                let class = format!("{name}_{}", v.name());
                let _ = writeln!(ts, "  if (v instanceof {class}) {{");
                let _ = writeln!(ts, "    w.i32({});", i + 1);
                if !v.fields().is_empty() {
                    let _ = writeln!(ts, "    const x = v as {class};");
                }
                for (j, f) in v.fields().iter().enumerate() {
                    let _ = writeln!(
                        ts,
                        "    w{}(w, x.{});",
                        self.conv(&f.as_type()),
                        field_name(f.name(), j)
                    );
                }
                ts.push_str("    return;\n  }\n");
            }
            let _ = writeln!(ts, "  throw new Error('{name}: not a variant');\n}}\n");
        }
        if self.is_error(name) {
            let ex = exception_name(name);
            let _ = writeln!(ts, "export class {ex} extends Error {{\n  error: {name};");
            let _ = writeln!(
                ts,
                "  constructor(error: {name}) {{\n    super('{name}');\n    this.error = error;\n  }}\n}}\n"
            );
        }
    }

    fn method_sig(&self, m: &Method) -> (String, String) {
        let args: Vec<String> = m
            .arguments()
            .iter()
            .map(|a| format!("{}: {}", ident(a.name()), self.ts_type(&a.as_type())))
            .collect();
        let ret = m
            .return_type()
            .map(|t| self.ts_type(t))
            .unwrap_or_else(|| "void".into());
        (args.join(", "), ret)
    }

    fn write_object(&mut self, ts: &mut String, o: &Object) -> Result<()> {
        let name = o.name();
        let clone = self.call_id(o.ffi_object_clone());
        let free = self.call_id(o.ffi_object_free());
        let class = if o.is_trait_interface() {
            format!("{name}Rust")
        } else {
            name.to_string()
        };
        if o.is_trait_interface() {
            // what the host implements, in ArkTS: the core calls it through its vtable (write_dispatch)
            write_doc(ts, o.docstring(), "");
            let _ = writeln!(ts, "export interface {name} {{");
            for m in o.methods() {
                let (args, ret) = self.method_sig(m);
                write_doc(ts, m.docstring(), "  ");
                let _ = writeln!(ts, "  {}({args}): {ret};", ident(m.name()));
            }
            ts.push_str("}\n\n");
            let _ = writeln!(
                ts,
                "const handles{name}: HandleMap<{name}> = new HandleMap<{name}>();\n"
            );
            let _ = writeln!(ts, "function lower{name}(v: {name}): number {{");
            let _ = writeln!(
                ts,
                "  if (v instanceof {class}) {{ return (v as {class}).cloneHandle(); }}"
            );
            let _ = writeln!(ts, "  return handles{name}.insert(v);\n}}");
            let _ = writeln!(ts, "function lift{name}(h: number): {name} {{");
            let _ = writeln!(ts, "  if (h % 2 == 1) {{ return handles{name}.get(h); }}");
            let _ = writeln!(ts, "  return new {class}(h);\n}}");
        } else {
            let _ = writeln!(
                ts,
                "function lower{name}(v: {name}): number {{\n  return v.cloneHandle();\n}}"
            );
            let _ = writeln!(
                ts,
                "function lift{name}(h: number): {name} {{\n  return new {name}(h);\n}}"
            );
        }
        let _ = writeln!(
            ts,
            "function r{name}(r: Reader): {name} {{\n  return lift{name}(r.u64());\n}}"
        );
        let _ = writeln!(
            ts,
            "function w{name}(w: Writer, v: {name}): void {{\n  w.u64(lower{name}(v));\n}}\n"
        );

        // the Rust object, by its handle
        write_doc(ts, o.docstring(), "");
        let implements = if o.is_trait_interface() {
            format!(" implements {name}")
        } else {
            String::new()
        };
        let _ = writeln!(ts, "export class {class}{implements} {{");
        let _ = writeln!(ts, "  private handle: number;");
        let _ = writeln!(
            ts,
            "  constructor(handle: number) {{\n    this.handle = handle;\n  }}"
        );
        let _ = writeln!(
            ts,
            "  cloneHandle(): number {{\n    return rustCall({clone}, [this.handle], null) as number;\n  }}"
        );
        let _ = writeln!(
            ts,
            "  /** Let go of this handle: the object goes when nothing else holds it. */"
        );
        let _ = writeln!(
            ts,
            "  destroy(): void {{\n    rustCall({free}, [this.handle], null);\n  }}"
        );
        for c in o.constructors() {
            let id = self.call_id(c.ffi_func());
            let args: Vec<String> = c
                .arguments()
                .iter()
                .map(|a| format!("{}: {}", ident(a.name()), self.ts_type(&a.as_type())))
                .collect();
            let lowered: Vec<String> = c
                .arguments()
                .iter()
                .map(|a| self.lower(&a.as_type(), &ident(a.name())))
                .collect();
            let fname = if c.name() == "new" {
                "create".to_string()
            } else {
                ident(c.name())
            };
            write_doc(ts, c.docstring(), "  ");
            let _ = writeln!(ts, "  static {fname}({}): {class} {{", args.join(", "));
            let err = match c.throws_type() {
                Some(t) => format!(
                    "(b: ArrayBuffer): Error => new {}(r{}(new Reader(b)))",
                    exception_name(&self.conv(t)),
                    self.conv(t)
                ),
                None => "null".into(),
            };
            let _ = writeln!(
                ts,
                "    return new {class}(rustCall({id}, [{}], {err}) as number);\n  }}",
                lowered.join(", ")
            );
        }
        for m in o.methods() {
            let id = self.call_id(m.ffi_func());
            let (args, ret) = self.method_sig(m);
            let mut lowered = vec!["this.cloneHandle()".to_string()];
            lowered.extend(
                m.arguments()
                    .iter()
                    .map(|a| self.lower(&a.as_type(), &ident(a.name()))),
            );
            write_doc(ts, m.docstring(), "  ");
            let _ = writeln!(ts, "  {}({args}): {ret} {{", ident(m.name()));
            self.write_call_body(
                ts,
                id,
                &lowered,
                m.return_type(),
                m.throws_type(),
                "    ",
                false,
            );
            ts.push_str("  }\n");
            // the same off ArkTS's thread, for a call that may wait on his computer
            let _ = writeln!(
                ts,
                "  async {}Async({args}): Promise<{ret}> {{",
                m.name().to_lower_camel_case()
            );
            self.write_call_body(
                ts,
                id,
                &lowered,
                m.return_type(),
                m.throws_type(),
                "    ",
                true,
            );
            ts.push_str("  }\n");
        }
        ts.push_str("}\n\n");
        Ok(())
    }

    fn write_converter(&self, ts: &mut String, t: &Type) {
        let c = self.conv(t);
        let ty = self.ts_type(t);
        match t {
            Type::Optional { inner_type } => {
                let i = self.conv(inner_type);
                let _ = writeln!(
                    ts,
                    "function r{c}(r: Reader): {ty} {{\n  return r.i8() == 0 ? null : r{i}(r);\n}}"
                );
                let _ = writeln!(
                    ts,
                    "function w{c}(w: Writer, v: {ty}): void {{\n  if (v === null) {{ w.i8(0); }} else {{ w.i8(1); w{i}(w, v as {}); }}\n}}",
                    self.ts_type(inner_type)
                );
            }
            Type::Sequence { inner_type } => {
                let i = self.conv(inner_type);
                let it = self.ts_type(inner_type);
                let _ = writeln!(
                    ts,
                    "function r{c}(r: Reader): {ty} {{\n  const n = r.i32();\n  const a: {ty} = [];\n  for (let k = 0; k < n; k++) {{ a.push(r{i}(r)); }}\n  return a;\n}}"
                );
                let _ = writeln!(
                    ts,
                    "function w{c}(w: Writer, v: {ty}): void {{\n  w.i32(v.length);\n  v.forEach((x: {it}) => {{ w{i}(w, x); }});\n}}"
                );
            }
            Type::Map {
                key_type,
                value_type,
            } => {
                let (k, v) = (self.conv(key_type), self.conv(value_type));
                let (kt, vt) = (self.ts_type(key_type), self.ts_type(value_type));
                let _ = writeln!(
                    ts,
                    "function r{c}(r: Reader): {ty} {{\n  const n = r.i32();\n  const m: {ty} = new Map<{kt}, {vt}>();\n  for (let k = 0; k < n; k++) {{ const key = r{k}(r); m.set(key, r{v}(r)); }}\n  return m;\n}}"
                );
                let _ = writeln!(
                    ts,
                    "function w{c}(w: Writer, m: {ty}): void {{\n  w.i32(m.size);\n  m.forEach((val: {vt}, key: {kt}) => {{ w{k}(w, key); w{v}(w, val); }});\n}}"
                );
            }
            // the primitives are in the runtime; records, enums and objects are written with their classes
            _ => {}
        }
    }

    /// The host's methods, by number: the native side hands each call the core makes here.
    fn write_dispatch(&mut self, ts: &mut String, objects: &[&Object]) {
        let mut cases = String::new();
        for o in objects.iter().filter(|o| o.has_callback_interface()) {
            for (i, (_, m)) in o.vtable_methods().iter().enumerate() {
                let key = format!("{}.{}", o.name(), m.name());
                let id = self.callbacks.len();
                self.callbacks.push((o.name().to_string(), i));
                if self.native.contains(&key) {
                    continue;
                }
                let lifted: Vec<String> = m
                    .arguments()
                    .iter()
                    .enumerate()
                    .map(|(j, a)| self.lift(&a.as_type(), &format!("a[{}]", j + 1)))
                    .collect();
                let call = format!(
                    "handles{}.get(a[0] as number).{}({})",
                    o.name(),
                    ident(m.name()),
                    lifted.join(", ")
                );
                let _ = writeln!(cases, "    case {id}: {{");
                match m.return_type() {
                    Some(t) => {
                        let _ = writeln!(cases, "      const v = {call};");
                        let _ = writeln!(cases, "      return ok({});", self.lower(t, "v"));
                    }
                    None => {
                        let _ = writeln!(cases, "      {call};\n      return ok(undefined);");
                    }
                }
                cases.push_str("    }\n");
            }
        }
        let _ = writeln!(
            ts,
            "function dispatch(cb: number, a: Array<number | ArrayBuffer>): CallResult {{"
        );
        let _ = writeln!(
            ts,
            "  try {{\n    switch (cb) {{\n{cases}    default:\n      return failed('no host method ' + cb);\n    }}"
        );
        let _ = writeln!(
            ts,
            "  }} catch (e) {{\n    return failed('host call ' + cb + ': ' + (e instanceof Error ? (e as Error).message + ' ' + ((e as Error).stack ?? '') : 'the host failed'));\n  }}\n}}\n"
        );
        ts.push_str("init(dispatch);\n");
    }

    // ---- the native side

    fn write_rust(&self, objects: &[&Object]) -> Result<String> {
        let mut rs = String::new();
        rs.push_str(
            "// Written by `uniffi-bindgen arkts` from the core's interface: do not edit.\n",
        );
        rs.push_str("use crate::rt::{Val, args_u64, args_f64, args_buf};\nuse uniffi::{RustBuffer, RustCallStatus};\nuse std::ffi::c_void;\n\n");
        rs.push_str("unsafe extern \"C\" {\n");
        for c in &self.calls {
            let f = &c.ffi;
            let mut params: Vec<String> = f
                .arguments()
                .iter()
                .map(|a| format!("{}: {}", a.name(), rust_ffi(&a.type_())))
                .collect();
            if f.has_rust_call_status_arg() {
                params.push("status: *mut RustCallStatus".into());
            }
            let ret = f
                .return_type()
                .map(|t| format!(" -> {}", rust_ffi(t)))
                .unwrap_or_default();
            let _ = writeln!(rs, "    fn {}({}){ret};", f.name(), params.join(", "));
        }
        for o in objects.iter().filter(|o| o.has_callback_interface()) {
            let _ = writeln!(
                rs,
                "    fn {}(vtable: *const VTable{});",
                o.ffi_init_callback().name(),
                o.name()
            );
        }
        rs.push_str("}\n\n");

        // the calls ArkTS makes, by number
        rs.push_str("/// Call the core's C function `id` with what ArkTS gave.\n");
        rs.push_str("pub(crate) unsafe fn call(id: u32, a: &mut [Val], status: &mut RustCallStatus) -> Val {\n    let status = status as *mut RustCallStatus;\n    unsafe { match id {\n");
        for (id, c) in self.calls.iter().enumerate() {
            let f = &c.ffi;
            let mut args: Vec<String> = f
                .arguments()
                .iter()
                .enumerate()
                .map(|(i, a)| arg_from_val(&a.type_(), i))
                .collect();
            if f.has_rust_call_status_arg() {
                args.push("status".into());
            }
            let call = format!("{}({})", f.name(), args.join(", "));
            let wrapped = match f.return_type() {
                None => format!("{{ {call}; Val::Void }}"),
                Some(FfiType::RustBuffer(_)) => format!("Val::Buf({call}.destroy_into_vec())"),
                Some(_) => format!("Val::Num({call} as f64)"),
            };
            let _ = writeln!(rs, "        {id} => {wrapped},");
        }
        rs.push_str("        _ => Val::Void,\n    } }\n}\n\n");

        // the host's vtables: each method hands its call to ArkTS, or to crate::native
        let mut cb_id = 0usize;
        for o in objects.iter().filter(|o| o.has_callback_interface()) {
            let name = o.name();
            let methods = o.vtable_methods();
            let _ = writeln!(rs, "#[repr(C)]\npub(crate) struct VTable{name} {{");
            rs.push_str("    uniffi_free: extern \"C\" fn(u64),\n    uniffi_clone: extern \"C\" fn(u64) -> u64,\n");
            for (cb, m) in &methods {
                let _ = writeln!(
                    rs,
                    "    {}: extern \"C\" fn({}),",
                    m.name().to_snake_case(),
                    cb_params(cb)
                        .iter()
                        .map(|(_, t)| t.clone())
                        .collect::<Vec<_>>()
                        .join(", ")
                );
            }
            rs.push_str("}\n\n");
            for (cb, m) in &methods {
                let fname = format!("{}_{}", name.to_snake_case(), m.name().to_snake_case());
                let params = cb_params(cb);
                let _ = writeln!(
                    rs,
                    "extern \"C\" fn {fname}({}) {{",
                    params
                        .iter()
                        .map(|(n, t)| format!("{n}: {t}"))
                        .collect::<Vec<_>>()
                        .join(", ")
                );
                if self.native.contains(&format!("{name}.{}", m.name())) {
                    let names: Vec<&str> = params.iter().map(|(n, _)| n.as_str()).collect();
                    let _ = writeln!(rs, "    crate::native::{fname}({});", names.join(", "));
                } else {
                    let mut vals = vec!["Val::Num(uniffi_handle as f64)".to_string()];
                    for a in cb
                        .arguments()
                        .iter()
                        .filter(|a| a.name() != "uniffi_handle" && a.name() != "uniffi_out_return")
                    {
                        vals.push(match a.type_() {
                            FfiType::RustBuffer(_) => {
                                format!("Val::Buf({}.destroy_into_vec())", a.name())
                            }
                            _ => format!("Val::Num({} as f64)", a.name()),
                        });
                    }
                    let status = "unsafe { &mut *uniffi_call_status }";
                    let out_type = cb
                        .arguments()
                        .iter()
                        .find(|a| a.name() == "uniffi_out_return")
                        .map(|a| a.type_());
                    match out_type {
                        Some(FfiType::MutReference(inner)) => {
                            let _ = writeln!(
                                rs,
                                "    if let Some(v) = crate::rt::callback_returning({cb_id}, vec![{}], {status}) {{",
                                vals.join(", ")
                            );
                            let set = match *inner {
                                FfiType::RustBuffer(_) => {
                                    "RustBuffer::from_vec(v.into_vec())".to_string()
                                }
                                ref t => format!("v.num() as {}", rust_ffi(t)),
                            };
                            let _ = writeln!(
                                rs,
                                "        unsafe {{ *uniffi_out_return = {set}; }}\n    }}"
                            );
                        }
                        _ => {
                            let _ = writeln!(
                                rs,
                                "    crate::rt::callback_void({cb_id}, vec![{}]);",
                                vals.join(", ")
                            );
                        }
                    }
                }
                rs.push_str("}\n");
                cb_id += 1;
            }
            let _ = writeln!(
                rs,
                "static VTABLE_{}: VTable{name} = VTable{name} {{",
                name.to_uppercase()
            );
            rs.push_str("    uniffi_free: crate::rt::foreign_free,\n    uniffi_clone: crate::rt::foreign_clone,\n");
            for (_, m) in &methods {
                let _ = writeln!(
                    rs,
                    "    {}: {}_{},",
                    m.name().to_snake_case(),
                    name.to_snake_case(),
                    m.name().to_snake_case()
                );
            }
            rs.push_str("};\n\n");
        }
        rs.push_str("/// Hand the core the host's vtables, once.\npub(crate) fn register_vtables() {\n    unsafe {\n");
        for o in objects.iter().filter(|o| o.has_callback_interface()) {
            let _ = writeln!(
                rs,
                "        {}(&VTABLE_{});",
                o.ffi_init_callback().name(),
                o.name().to_uppercase()
            );
        }
        rs.push_str("    }\n}\n");
        Ok(rs)
    }
}

/// The Rust type of a C-layer value.
fn rust_ffi(t: &FfiType) -> String {
    match t {
        FfiType::UInt8 => "u8".into(),
        FfiType::Int8 => "i8".into(),
        FfiType::UInt16 => "u16".into(),
        FfiType::Int16 => "i16".into(),
        FfiType::UInt32 => "u32".into(),
        FfiType::Int32 => "i32".into(),
        FfiType::UInt64 | FfiType::Handle => "u64".into(),
        FfiType::Int64 => "i64".into(),
        FfiType::Float32 => "f32".into(),
        FfiType::Float64 => "f64".into(),
        FfiType::RustBuffer(_) => "RustBuffer".into(),
        FfiType::RustCallStatus => "RustCallStatus".into(),
        FfiType::VoidPointer => "*mut c_void".into(),
        FfiType::MutReference(inner) => format!("*mut {}", rust_ffi(inner)),
        FfiType::Reference(inner) => format!("*const {}", rust_ffi(inner)),
        other => unimplemented!("C type {other:?}"),
    }
}

/// The Rust expression taking argument `i` of a call from what ArkTS gave.
fn arg_from_val(t: &FfiType, i: usize) -> String {
    match t {
        FfiType::RustBuffer(_) => format!("args_buf(a, {i})"),
        FfiType::Float32 => format!("args_f64(a, {i}) as f32"),
        FfiType::Float64 => format!("args_f64(a, {i})"),
        FfiType::UInt64 | FfiType::Handle => format!("args_u64(a, {i})"),
        other => format!("args_f64(a, {i}) as {}", rust_ffi(other)),
    }
}

/// A vtable method's parameters, by name and Rust type, the call status last.
fn cb_params(cb: &uniffi_bindgen::interface::FfiCallbackFunction) -> Vec<(String, String)> {
    let mut p: Vec<(String, String)> = cb
        .arguments()
        .iter()
        .map(|a| (a.name().to_string(), rust_ffi(&a.type_())))
        .collect();
    if cb.has_rust_call_status_arg() {
        p.push(("uniffi_call_status".into(), "*mut RustCallStatus".into()));
    }
    p
}

fn write_doc(ts: &mut String, doc: Option<&str>, pad: &str) {
    if let Some(doc) = doc {
        let _ = writeln!(ts, "{pad}/**");
        for line in doc.lines() {
            let _ = writeln!(ts, "{pad} * {}", line.replace("*/", "* /"));
        }
        let _ = writeln!(ts, "{pad} */");
    }
}

/// The runtime the generated ArkTS stands on: UniFFI's byte format, and calls through the native module.
const ETS_HEADER: &str = r#"// Written by `uniffi-bindgen arkts` from the core's interface: do not edit.
// The core (crates/airband-radio) as ArkTS: what Swift and Kotlin get from UniFFI, for HarmonyOS.
import { call, callAsync, init, CallResult } from 'libairband_ohos.so';
import { util } from '@kit.ArkTS';

const encoder: util.TextEncoder = new util.TextEncoder();
const decoder: util.TextDecoder = util.TextDecoder.create('utf-8');

/** UniFFI's byte format being read: big-endian, strings and sequences with an i32 count first. */
class Reader {
  private view: DataView;
  private bytes: Uint8Array;
  private pos: number = 0;
  constructor(b: ArrayBuffer) {
    this.view = new DataView(b);
    this.bytes = new Uint8Array(b);
  }
  i8(): number { const v = this.view.getInt8(this.pos); this.pos += 1; return v; }
  u8(): number { const v = this.view.getUint8(this.pos); this.pos += 1; return v; }
  i16(): number { const v = this.view.getInt16(this.pos); this.pos += 2; return v; }
  u16(): number { const v = this.view.getUint16(this.pos); this.pos += 2; return v; }
  i32(): number { const v = this.view.getInt32(this.pos); this.pos += 4; return v; }
  u32(): number { const v = this.view.getUint32(this.pos); this.pos += 4; return v; }
  u64(): number { const hi = this.u32(); const lo = this.u32(); return hi * 4294967296 + lo; }
  i64(): number { const hi = this.i32(); const lo = this.u32(); return hi * 4294967296 + lo; }
  f32(): number { const v = this.view.getFloat32(this.pos); this.pos += 4; return v; }
  f64(): number { const v = this.view.getFloat64(this.pos); this.pos += 8; return v; }
  take(n: number): Uint8Array { const v = this.bytes.slice(this.pos, this.pos + n); this.pos += n; return v; }
}

/** UniFFI's byte format being written. */
class Writer {
  private bytes: Uint8Array = new Uint8Array(64);
  private view: DataView = new DataView(this.bytes.buffer);
  private pos: number = 0;
  private room(n: number): void {
    if (this.pos + n <= this.bytes.length) { return; }
    let size = this.bytes.length * 2;
    while (size < this.pos + n) { size *= 2; }
    const grown = new Uint8Array(size);
    grown.set(this.bytes.subarray(0, this.pos));
    this.bytes = grown;
    this.view = new DataView(grown.buffer);
  }
  i8(v: number): void { this.room(1); this.view.setInt8(this.pos, v); this.pos += 1; }
  u8(v: number): void { this.room(1); this.view.setUint8(this.pos, v); this.pos += 1; }
  i16(v: number): void { this.room(2); this.view.setInt16(this.pos, v); this.pos += 2; }
  u16(v: number): void { this.room(2); this.view.setUint16(this.pos, v); this.pos += 2; }
  i32(v: number): void { this.room(4); this.view.setInt32(this.pos, v); this.pos += 4; }
  u32(v: number): void { this.room(4); this.view.setUint32(this.pos, v); this.pos += 4; }
  u64(v: number): void { this.u32(Math.floor(v / 4294967296)); this.u32(v % 4294967296); }
  i64(v: number): void { const hi = Math.floor(v / 4294967296); this.i32(hi); this.u32(v - hi * 4294967296); }
  f32(v: number): void { this.room(4); this.view.setFloat32(this.pos, v); this.pos += 4; }
  f64(v: number): void { this.room(8); this.view.setFloat64(this.pos, v); this.pos += 8; }
  put(b: Uint8Array): void { this.room(b.length); this.bytes.set(b, this.pos); this.pos += b.length; }
  done(): ArrayBuffer { return this.bytes.slice(0, this.pos).buffer; }
}

function bufOf(write: (w: Writer) => void): ArrayBuffer {
  const w = new Writer();
  write(w);
  return w.done();
}
function strBuf(s: string): ArrayBuffer {
  const b = utf8(s);
  return b.slice(0).buffer;
}
function strOf(b: ArrayBuffer): string {
  return decoder.decodeToString(new Uint8Array(b));
}

function rI8(r: Reader): number { return r.i8(); }
function wI8(w: Writer, v: number): void { w.i8(v); }
function rU8(r: Reader): number { return r.u8(); }
function wU8(w: Writer, v: number): void { w.u8(v); }
function rI16(r: Reader): number { return r.i16(); }
function wI16(w: Writer, v: number): void { w.i16(v); }
function rU16(r: Reader): number { return r.u16(); }
function wU16(w: Writer, v: number): void { w.u16(v); }
function rI32(r: Reader): number { return r.i32(); }
function wI32(w: Writer, v: number): void { w.i32(v); }
function rU32(r: Reader): number { return r.u32(); }
function wU32(w: Writer, v: number): void { w.u32(v); }
function rI64(r: Reader): number { return r.i64(); }
function wI64(w: Writer, v: number): void { w.i64(v); }
function rU64(r: Reader): number { return r.u64(); }
function wU64(w: Writer, v: number): void { w.u64(v); }
function rF32(r: Reader): number { return r.f32(); }
function wF32(w: Writer, v: number): void { w.f32(v); }
function rF64(r: Reader): number { return r.f64(); }
function wF64(w: Writer, v: number): void { w.f64(v); }
function rBool(r: Reader): boolean { return r.i8() != 0; }
function wBool(w: Writer, v: boolean): void { w.i8(v ? 1 : 0); }
function rStr(r: Reader): string { const n = r.i32(); return decoder.decodeToString(r.take(n)); }
/** A string's UTF-8: this system's encoder gives nothing at all for an empty string. */
function utf8(s: string): Uint8Array { return s.length == 0 ? new Uint8Array(0) : (encoder.encodeInto(s) ?? new Uint8Array(0)); }
function wStr(w: Writer, v: string): void { const b = utf8(v); w.i32(b.length); w.put(b); }
function rBytes(r: Reader): Uint8Array { const n = r.i32(); return r.take(n); }
function wBytes(w: Writer, v: Uint8Array): void { w.i32(v.length); w.put(v); }

/** The host's objects the core holds, by the odd numbers UniFFI gives foreign handles. Kept for the app's life. */
class HandleMap<T> {
  private items: Map<number, T> = new Map<number, T>();
  private ids: Map<T, number> = new Map<T, number>();
  private next: number = 1;
  insert(v: T): number {
    const had = this.ids.get(v);
    if (had !== undefined) { return had; }
    const h = this.next;
    this.next += 2;
    this.items.set(h, v);
    this.ids.set(v, h);
    return h;
  }
  get(h: number): T {
    const v = this.items.get(h);
    if (v === undefined) { throw new Error('no host object ' + h); }
    return v;
  }
}

function rustCall(id: number, args: Array<number | ArrayBuffer>, err: ((b: ArrayBuffer) => Error) | null): number | ArrayBuffer | undefined {
  const res: CallResult = call(id, args);
  if (res.code == 0) { return res.value; }
  if (res.code == 1 && err !== null) { throw err(res.value as ArrayBuffer); }
  if (res.code == 2 && res.value instanceof ArrayBuffer) { throw new Error(strOf(res.value as ArrayBuffer)); }
  throw new Error('the core failed (' + res.code + ')');
}

async function rustCallAsync(id: number, args: Array<number | ArrayBuffer>, err: ((b: ArrayBuffer) => Error) | null): Promise<number | ArrayBuffer | undefined> {
  const res: CallResult = await callAsync(id, args);
  if (res.code == 0) { return res.value; }
  if (res.code == 1 && err !== null) { throw err(res.value as ArrayBuffer); }
  if (res.code == 2 && res.value instanceof ArrayBuffer) { throw new Error(strOf(res.value as ArrayBuffer)); }
  throw new Error('the core failed (' + res.code + ')');
}

function ok(v: number | ArrayBuffer | undefined): CallResult {
  const r: CallResult = { code: 0, value: v };
  return r;
}
function failed(message: string): CallResult {
  const r: CallResult = { code: 2, value: strBuf(message) };
  return r;
}

"#;

//! The module descriptor: the JSON the proc macros embed, read back
//! from the built cdylib through `pwrs_module_descriptor`.
//!
//! Several structs have `#[allow(dead_code)]`: a field the generator
//! does not read is still part of the contract with `pwrs-macros`.
//! `rust` is the Rust identifier, `Param::optional` is recorded even
//! though the block's bound word says whether a parameter was bound,
//! and `Param::raw` even though the macro turns it into `clr`.
//! `RUSTFLAGS="--force-warn dead_code"` lists them past the attribute.

use serde::Deserialize;
use std::path::Path;

use crate::Error;

#[derive(Debug, Deserialize)]
pub struct Module {
    pub abi: u32,
    pub name: String,
    pub cmdlets: Vec<Cmdlet>,
    #[serde(default)]
    pub classes: Vec<Class>,
    #[serde(default)]
    pub completers: Vec<Completer>,
    #[serde(default)]
    pub transforms: Vec<Transform>,
    #[serde(default)]
    pub feedback: Vec<FeedbackProvider>,
    #[serde(default)]
    pub providers: Vec<Provider>,
    /// Whether the module declared an import hook. The shell has its
    /// lifecycle class, and the module script its removal block, only
    /// when the module declared at least one of the four hooks or a
    /// feedback provider.
    #[serde(default)]
    pub on_import: bool,
    /// Whether the module declared a removal hook.
    #[serde(default)]
    pub on_remove: bool,
    /// Whether the module declared a load hook.
    #[serde(default)]
    pub on_load: bool,
    /// Whether the module declared an unload hook.
    #[serde(default)]
    pub on_unload: bool,
}

impl Module {
    /// Whether the module declared any lifecycle hook, or a feedback
    /// provider, which is registered as the module loads and removed as it
    /// unloads.
    pub fn has_hooks(&self) -> bool {
        self.on_import || self.on_remove || self.on_load || self.on_unload || !self.feedback.is_empty()
    }
}

/// One `#[feedback]` provider: the id the generated provider passes back,
/// what PowerShell shows of it, and its `FeedbackTrigger` flags.
#[derive(Debug, Deserialize)]
pub struct FeedbackProvider {
    pub id: u32,
    pub name: String,
    pub description: String,
    pub trigger: u32,
}

#[derive(Debug, Deserialize)]
pub struct Completer {
    pub id: u32,
    pub cmdlet: String,
    pub parameter: String,
}

/// One `#[transform]` function: the parameter whose argument it runs
/// over, and the id the generated attribute passes back when it runs.
#[derive(Debug, Deserialize)]
pub struct Transform {
    pub id: u32,
    pub cmdlet: String,
    pub parameter: String,
}

/// One provider as the descriptor JSON describes it. Every field is
/// part of the contract with `pwrs-macros`, read or not.
#[derive(Debug, Deserialize)]
#[allow(dead_code)]
pub struct Provider {
    pub id: u32,
    pub name: String,
    pub rust: String,
    #[serde(default)]
    pub capabilities: Vec<String>,
    pub description: String,
}

#[derive(Debug, Deserialize)]
pub struct Class {
    pub id: u32,
    pub name: String,
    pub rust: String,
    /// The Rust type's path: `module_path!()` where it is declared, then
    /// its name, as it appears in the class's record in the library.
    #[serde(default)]
    pub path: String,
    /// `copied`, `proxy`, `psobject`, or `enum`.
    pub mode: String,
    /// A proxy class whose values report the bytes of native memory they
    /// own.
    #[serde(default)]
    pub native_bytes: bool,
    /// The PowerShell name of the method whose text is the class's
    /// default view, for a proxy class that names one.
    #[serde(default)]
    pub view: Option<String>,
    /// The text a copied class's `ToString()` shows: a format over its
    /// property names, `{{` and `}}` standing for braces.
    #[serde(default)]
    pub show: Option<String>,
    /// The properties a table of the class shows, in order; empty for a
    /// class that names none.
    #[serde(default)]
    pub columns: Vec<String>,
    /// The PowerShell name of the method returning a list's `Count`.
    #[serde(default)]
    pub count: Option<String>,
    /// The method reading one element of a list, by index.
    #[serde(default)]
    pub item: Option<String>,
    /// The method writing one element of a list, by index.
    #[serde(default)]
    pub set_item: Option<String>,
    /// The method returning a stream's next element, null at its end.
    #[serde(default)]
    pub next: Option<String>,
    /// The method ordering two objects of the class.
    #[serde(default)]
    pub compare: Option<String>,
    /// The method that returns whether two objects of the class are
    /// equal.
    #[serde(default)]
    pub equals: Option<String>,
    /// The method returning a hash, the same for objects that are equal.
    #[serde(default)]
    pub hash: Option<String>,
    /// The method behind `+`, as `op_Addition`.
    #[serde(default)]
    pub add: Option<String>,
    /// The method behind `-`, as `op_Subtraction`.
    #[serde(default)]
    pub sub: Option<String>,
    /// The method behind `*`, as `op_Multiply`.
    #[serde(default)]
    pub mul: Option<String>,
    /// The method behind `/`, as `op_Division`.
    #[serde(default)]
    pub div: Option<String>,
    /// The method behind `%`, as `op_Modulus`.
    #[serde(default)]
    pub rem: Option<String>,
    /// The methods behind implicit conversion operators: a static taking
    /// another type and returning the class converts from that type, and
    /// one taking the class converts to the type it returns.
    #[serde(default)]
    pub implicit: Vec<String>,
    /// The methods behind explicit conversion operators, the same way.
    #[serde(default)]
    pub explicit: Vec<String>,
    /// The two functions behind the class's PSTypeConverter, converting
    /// from any value and to any type; empty for a class without one.
    #[serde(default)]
    pub converter: Vec<String>,
    /// Script classes may derive from the class: it is unsealed, its
    /// public instance methods are virtual, and a proxy class has a
    /// protected constructor making its Default value.
    #[serde(default)]
    pub inheritable: bool,
    /// The .NET class a proxy class derives from, by its C# name.
    #[serde(default)]
    pub base: Option<String>,
    /// The .NET interfaces a proxy class implements beside the ones its
    /// roles make, by their C# names.
    #[serde(default)]
    pub implements: Vec<String>,
    /// The events a proxy class declares of its own, beside the abstract
    /// ones of its base and interfaces.
    #[serde(default)]
    pub events: Vec<EventDecl>,
    /// The abstract members of a proxy class's base and interfaces that
    /// throw NotSupportedException when no `#[member]` method backs them,
    /// each named as `#[member]` names one.
    #[serde(default)]
    pub stubs: Vec<String>,
    pub description: String,
    pub fields: Vec<Field>,
    /// Present for `enum` mode only.
    #[serde(default)]
    pub variants: Vec<Variant>,
    /// The `#[psmethods]` methods; only a proxy class may have any.
    #[serde(default)]
    pub methods: Vec<Method>,
    /// The .NET attributes the class's `attribute(...)` keys name.
    #[serde(default)]
    pub attributes: Vec<PassedAttribute>,
}

/// One event a proxy class's `events` key declares.
#[derive(Debug, Deserialize)]
pub struct EventDecl {
    pub name: String,
    /// The delegate type's full C# name, `System.EventHandler` when the
    /// key gave none.
    #[serde(rename = "type")]
    pub ty: String,
}

/// One `#[psmethods]` method as the descriptor JSON describes it. Every
/// field is part of the contract with `pwrs-macros`, read or not.
#[derive(Debug, Deserialize)]
#[allow(dead_code)]
pub struct Method {
    pub name: String,
    pub rust: String,
    pub index: u32,
    pub help: String,
    pub params: Vec<MethodParam>,
    /// `None` for a method returning nothing.
    pub ret: Option<MethodRet>,
    /// A method with no receiver: emitted as `static` on the class.
    #[serde(default, rename = "static")]
    pub is_static: bool,
    /// Takes `&mut self`: the generated method enters the object's gate
    /// exclusively. A `&self` method enters it as shared. A descriptor
    /// from a `pwrs-macros` that writes no `mutable` reads as exclusive
    /// for every method, since its methods run on a mutable reference
    /// whichever receiver they declare.
    #[serde(default = "exclusive_when_unstated")]
    pub mutable: bool,
    /// The static named `new` returning the class: emitted as the
    /// class's constructor, so a script reaches it as `[Type]::new()`.
    #[serde(default)]
    pub constructor: bool,
    /// The base or interface member the method backs, as its
    /// `#[member]` names it: the member's name, or its declaring type's
    /// C# name, a dot and the member's name.
    #[serde(default)]
    pub member: Option<String>,
    /// For `new`, the indexes of the arguments its `#[base(...)]` passes
    /// to the base class's constructor, in that constructor's order.
    #[serde(default)]
    pub base_args: Option<Vec<usize>>,
    /// A `#[base]` method: it returns the base class constructor's
    /// arguments for an object Rust makes outside `new`, as an object[].
    #[serde(default)]
    pub base: bool,
    /// The type of each argument a `#[base]` method returns.
    #[serde(default)]
    pub base_ret: Option<Vec<MethodRet>>,
    /// The type of each element of the tuple a `#[member]` method
    /// returns, for the member's result and its out arguments; `ret` is
    /// then `None`.
    #[serde(default)]
    pub ret_parts: Option<Vec<MethodRet>>,
    /// The .NET attributes the method's `#[attribute(...)]` marks name.
    #[serde(default)]
    pub attributes: Vec<PassedAttribute>,
}

impl Method {
    /// Whether the call returns one object[]: the elements of the tuple
    /// the method returns, or its one result, then the value each `&mut`
    /// argument has when the method returns.
    pub fn packed(&self) -> bool {
        self.ret_parts.is_some() || self.params.iter().any(|p| p.by_ref)
    }
}

/// The receiver kind of a method whose descriptor states none.
fn exclusive_when_unstated() -> bool {
    true
}

/// One method argument as the descriptor JSON describes it.
#[derive(Debug, Deserialize)]
#[allow(dead_code)]
pub struct MethodParam {
    pub name: String,
    pub rust: String,
    pub index: u32,
    pub clr: String,
    #[serde(default)]
    pub value_type: bool,
    pub slot: String,
    pub optional: bool,
    /// A `&mut` argument: the call returns the value it has when the
    /// method returns, for a ref argument of the member it backs.
    #[serde(default)]
    pub by_ref: bool,
}

/// A method's return type as the descriptor JSON describes it.
#[derive(Debug, Deserialize, Clone)]
pub struct MethodRet {
    pub clr: String,
    #[serde(default)]
    pub value_type: bool,
    pub optional: bool,
}

/// One member of a `#[psenum]`.
#[derive(Debug, Deserialize)]
pub struct Variant {
    pub name: String,
    pub value: i64,
    pub help: String,
}

/// One class field as the descriptor JSON describes it. Every field is
/// part of the contract with `pwrs-macros`, read or not.
#[derive(Debug, Deserialize)]
#[allow(dead_code)]
pub struct Field {
    pub name: String,
    pub rust: String,
    pub index: u32,
    pub clr: String,
    /// The CLR type is a value type such as an enum, boxed without a
    /// null check.
    #[serde(default)]
    pub value_type: bool,
    pub slot: String,
    pub optional: bool,
    pub help: String,
    /// The .NET attributes the field's `attribute(...)` keys name.
    #[serde(default)]
    pub attributes: Vec<PassedAttribute>,
}

#[derive(Debug, Deserialize)]
pub struct Cmdlet {
    pub id: u32,
    pub verb: String,
    pub noun: String,
    pub name: String,
    pub rust: String,
    pub should_process: bool,
    #[serde(default)]
    pub dynamic_params: bool,
    pub confirm_impact: Option<String>,
    pub default_set: Option<String>,
    pub aliases: Vec<String>,
    pub output_types: Vec<String>,
    /// Declared with `SupportsPaging`, so the engine adds -First, -Skip
    /// and -IncludeTotalCount.
    #[serde(default)]
    pub supports_paging: bool,
    /// Declared with `SupportsTransactions`, so Windows PowerShell adds
    /// -UseTransaction.
    #[serde(default)]
    pub supports_transactions: bool,
    /// The `HelpUri` that `Get-Help -Online` opens.
    #[serde(default)]
    pub help_uri: Option<String>,
    /// The `RemotingCapability` member declared, such as `PowerShell`.
    #[serde(default)]
    pub remoting_capability: Option<String>,
    /// Who runs `-AsJob`, which the shell then declares: `cmdlet` for a
    /// cmdlet that starts its own job, `runtime` for the runtime to run
    /// its job phases.
    #[serde(default)]
    pub as_job: Option<String>,
    /// The command this cmdlet wraps, as `Verb-Noun`: its parameters,
    /// `[Cmdlet]` settings and output types are copied onto the shell's
    /// class from the command's own declarations.
    #[serde(default)]
    pub wraps: Option<String>,
    /// The .NET attributes the cmdlet's `attribute(...)` keys name.
    #[serde(default)]
    pub attributes: Vec<PassedAttribute>,
    pub synopsis: String,
    pub description: String,
    pub params: Vec<Param>,
}

/// One parameter as the descriptor JSON describes it. Every field is
/// part of the contract with `pwrs-macros`, read or not.
#[derive(Debug, Deserialize)]
#[allow(dead_code)]
pub struct Param {
    pub name: String,
    pub rust: String,
    pub index: u32,
    pub clr: String,
    /// The CLR type is a value type such as an enum, boxed without a
    /// null check.
    #[serde(default)]
    pub value_type: bool,
    pub slot: String,
    pub optional: bool,
    pub mandatory: bool,
    pub position: Option<i64>,
    /// The parameter sets the parameter belongs to; empty for every set.
    #[serde(default)]
    pub sets: Vec<String>,
    /// The one set a descriptor from a pwrs-macros without `sets` names,
    /// folded into `sets` when the descriptor is read.
    #[serde(default)]
    pub set: Option<String>,
    pub pipeline: bool,
    pub pipeline_by_name: bool,
    pub remaining: bool,
    pub aliases: Vec<String>,
    pub help: String,
    pub validate_set: Vec<String>,
    pub validate_range: Option<(i64, i64)>,
    pub validate_pattern: Option<String>,
    pub not_null_or_empty: bool,
    pub dont_show: bool,
    pub literal_path: bool,
    /// Declared as `object`, so the engine's binder does not convert
    /// the argument to the parameter's own type.
    #[serde(default)]
    pub raw: bool,
    /// Declared with `[AllowEmptyCollection]`, so a mandatory collection
    /// parameter takes an empty one.
    #[serde(default)]
    pub allow_empty_collection: bool,
    /// Declared with `[AllowEmptyString]`, so a mandatory string parameter
    /// takes an empty one.
    #[serde(default)]
    pub allow_empty_string: bool,
    /// Declared with `[ValidateLength(min, max)]`.
    #[serde(default)]
    pub validate_length: Option<(i64, i64)>,
    /// Declared with `[ValidateCount(min, max)]`.
    #[serde(default)]
    pub validate_count: Option<(i64, i64)>,
    /// The script `[Pwrs.ValidateScriptText]` runs for each element.
    #[serde(default)]
    pub validate_script: Option<String>,
    /// Declared with `[ValidateNotNull]`.
    #[serde(default)]
    pub validate_not_null: bool,
    /// Declared with `[AllowNull]`, so a mandatory parameter takes `$null`.
    #[serde(default)]
    pub allow_null: bool,
    /// Declared with `[SupportsWildcards]`, and marked as taking wildcards
    /// in the help.
    #[serde(default)]
    pub supports_wildcards: bool,
    /// Declared with `[Credential]`, so a user name binds by prompting for
    /// the password.
    #[serde(default)]
    pub credential: bool,
    /// Declared with the module's `PwrsValidateWith`, which runs the
    /// parameter's Rust function over the converted value.
    #[serde(default)]
    pub validate_with: bool,
    /// The .NET attributes the parameter's `attribute(...)` keys name.
    #[serde(default)]
    pub attributes: Vec<PassedAttribute>,
}

/// A .NET attribute an `attribute(...)` key puts on a generated cmdlet,
/// parameter, class, property or method: its type's full name and its
/// arguments as the module wrote them, each converted at build time to
/// what the constructor parameter or member it lands in takes.
#[derive(Debug, Deserialize, Clone)]
pub struct PassedAttribute {
    #[serde(rename = "type")]
    pub ty: String,
    #[serde(default)]
    pub args: Vec<PassedValue>,
    #[serde(default)]
    pub named: Vec<PassedNamed>,
}

/// One named argument: the attribute's property or field, and its value.
#[derive(Debug, Deserialize, Clone)]
pub struct PassedNamed {
    pub name: String,
    pub value: PassedValue,
}

/// An argument as the module wrote it, a Rust literal.
#[derive(Debug, Deserialize, Clone, PartialEq)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum PassedValue {
    String { value: String },
    /// An integer's digits, with its sign.
    Int { text: String },
    /// A floating-point number's digits, with its sign.
    Float { text: String },
    Bool { value: bool },
    Char { value: String },
    Null,
    Array { items: Vec<PassedValue> },
}

#[repr(C)]
struct RawDescriptor {
    json_utf8: *const u8,
    json_len: usize,
}

/// Loads the cdylib and reads its descriptor. The library exports
/// nothing that runs at load, so loading it here has no side effect.
pub fn read(cdylib: &Path) -> Result<Module, Error> {
    let lib = unsafe { libloading::Library::new(cdylib) }.map_err(|e| Error::msg(format!("cannot load {}: {e}", cdylib.display())))?;
    let json = unsafe {
        let f: libloading::Symbol<unsafe extern "C" fn() -> RawDescriptor> =
            lib.get(b"pwrs_module_descriptor\0").map_err(|e| Error::msg(format!("{} exports no pwrs_module_descriptor: {e}", cdylib.display())))?;
        let raw = f();
        if raw.json_utf8.is_null() {
            return Err(Error::msg("pwrs_module_descriptor returned a null pointer"));
        }
        let bytes = std::slice::from_raw_parts(raw.json_utf8, raw.json_len);
        String::from_utf8_lossy(bytes).into_owned()
    };
    let mut module: Module = serde_json::from_str(&json).map_err(|e| Error::msg(format!("descriptor is not valid JSON: {e}\n{json}")))?;
    if module.abi != 1 {
        return Err(Error::msg(format!("descriptor ABI {} is not supported by this cargo-pwrs", module.abi)));
    }
    fold_single_sets(&mut module);
    Ok(module)
}

/// Moves each parameter's `set`, the one set a descriptor from a
/// pwrs-macros without `sets` names, into `sets`, so everything after
/// the read consults `sets` alone.
fn fold_single_sets(module: &mut Module) {
    for p in module.cmdlets.iter_mut().flat_map(|c| c.params.iter_mut()) {
        if let Some(one) = p.set.take()
            && p.sets.is_empty()
        {
            p.sets.push(one);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A one-cmdlet descriptor whose one parameter has `sets_json`,
    /// the parameter's set keys as JSON members.
    fn with_sets(sets_json: &str) -> Module {
        let json = format!(
            r#"{{"abi": 1, "name": "Demo", "cmdlets": [{{
                "id": 0, "verb": "Get", "noun": "Thing", "name": "Get-Thing", "rust": "GetThing",
                "should_process": false, "confirm_impact": null, "default_set": null,
                "aliases": [], "output_types": [], "synopsis": "", "description": "",
                "params": [{{
                    "name": "Destination", "rust": "destination", "index": 0, "clr": "System.String",
                    "slot": "str16", "optional": true, "mandatory": false, "position": null, {sets_json}
                    "pipeline": false, "pipeline_by_name": false, "remaining": false, "aliases": [],
                    "help": "", "validate_set": [], "validate_range": null, "validate_pattern": null,
                    "not_null_or_empty": false, "dont_show": false, "literal_path": false
                }}]
            }}]}}"#
        );
        let mut module: Module = serde_json::from_str(&json).expect("descriptor");
        fold_single_sets(&mut module);
        module
    }

    #[test]
    fn a_parameter_reads_every_set_it_names_and_an_older_single_set_as_one() {
        assert_eq!(with_sets(r#""sets": ["Path", "LiteralPath"],"#).cmdlets[0].params[0].sets, ["Path", "LiteralPath"]);
        assert_eq!(with_sets(r#""set": "ByName","#).cmdlets[0].params[0].sets, ["ByName"]);
        assert!(with_sets(r#""set": null,"#).cmdlets[0].params[0].sets.is_empty());
        assert!(with_sets("").cmdlets[0].params[0].sets.is_empty());
    }
}

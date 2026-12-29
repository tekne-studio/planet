//! Puts a budget into a WASM module, so a call that never returns is stopped
//! by what it did and never by a clock: the same call stops at the same place
//! on every machine, however busy.
//!
//! The module comes out with one more export, [`BUDGET`], a mutable `i64` its
//! host sets before each call. It starts at zero, so a call nobody gave a
//! budget does nothing. Two places take from it, and trap once it is below
//! zero: a function's entry, by the instructions outside its loops, and each
//! turn of a loop, by those of one turn, and each by what the counting itself
//! runs: a loop of nothing spends as fast as one that works. Both sides of an
//! `if` are counted, so what is taken is never less than what is run. Code
//! that takes no turn and enters no function ends by itself, so nothing else
//! has to ask.
//!
//! An instruction that moves memory works as long as it is asked to: it takes
//! one for each eight bytes besides. A module with an instruction this crate
//! cannot tell the work of is refused.

use wasm_encoder::{
    BlockType, CodeSection, ConstExpr, Encode, ExportKind, ExportSection, GlobalSection,
    GlobalType, Instruction, Module, RawSection, ValType,
};
use wasmparser::types::TypesRef;
use wasmparser::{
    BinaryReaderError, ExternalKind, FunctionBody, Operator, Parser, Payload, Validator,
    WasmFeatures,
};

/// The name the budget is exported by.
pub const BUDGET: &str = "budget";

/// The instructions [`take`] puts in, which run each time it does.
const COUNTING: i64 = 8;

/// What a module may use: WebAssembly 2.0 and calls in the last place,
/// without SIMD, whose work is not one instruction's.
const FEATURES: WasmFeatures = WasmFeatures::WASM2
    .difference(WasmFeatures::SIMD)
    .union(WasmFeatures::TAIL_CALL);

/// The module with its budget, or why it cannot have one.
pub fn metered(wasm: &[u8]) -> Result<Vec<u8>, String> {
    let types = Validator::new_with_features(FEATURES)
        .validate_all(wasm)
        .map_err(said)?;
    let types = types.as_ref();
    // The budget is the global after the module's own.
    let budget = types.global_count();
    let mut out = Module::new();
    let mut code = CodeSection::new();
    let (mut function, mut last) = (types.function_count(), 0);
    let (mut held, mut exported) = (false, false);
    for payload in Parser::new(0).parse_all(wasm) {
        let payload = payload.map_err(said)?;
        match &payload {
            Payload::Version { .. } | Payload::End(_) => {}
            Payload::GlobalSection(reader) => {
                let mut globals = GlobalSection::new();
                let mut own = reader.clone().into_iter_with_offsets();
                let mut from = own.next().transpose().map_err(said)?.map(|(at, _)| at);
                while let Some(start) = from {
                    from = own.next().transpose().map_err(said)?.map(|(at, _)| at);
                    globals.raw(&wasm[start..from.unwrap_or(reader.range().end)]);
                }
                out.section(hold(&mut globals));
                held = true;
            }
            Payload::ExportSection(reader) => {
                if !held {
                    out.section(hold(&mut GlobalSection::new()));
                    held = true;
                }
                let mut exports = ExportSection::new();
                for export in reader.clone() {
                    let export = export.map_err(said)?;
                    if export.name == BUDGET {
                        return Err(format!("it exports `{BUDGET}` already"));
                    }
                    exports.export(export.name, kind(export.kind)?, export.index);
                }
                exports.export(BUDGET, ExportKind::Global, budget);
                out.section(&exports);
                exported = true;
            }
            Payload::CodeSectionStart { count, .. } => {
                last = function;
                function -= count;
            }
            Payload::CodeSectionEntry(body) => {
                code.raw(&counted(wasm, body, params(&types, function), budget)?);
                function += 1;
                if function == last {
                    out.section(&code);
                }
            }
            other => {
                let (id, range) = other.as_section().ok_or("it is not one plain module")?;
                out.section(&RawSection {
                    id,
                    data: &wasm[range],
                });
            }
        }
    }
    match exported {
        true => Ok(out.finish()),
        false => Err("it exports nothing to call".to_owned()),
    }
}

fn said(why: BinaryReaderError) -> String {
    why.to_string()
}

/// The budget, after the globals there are.
fn hold(globals: &mut GlobalSection) -> &GlobalSection {
    let budget = GlobalType {
        val_type: ValType::I64,
        mutable: true,
        shared: false,
    };
    globals.global(budget, &ConstExpr::i64_const(0))
}

fn kind(kind: ExternalKind) -> Result<ExportKind, String> {
    match kind {
        ExternalKind::Func => Ok(ExportKind::Func),
        ExternalKind::Table => Ok(ExportKind::Table),
        ExternalKind::Memory => Ok(ExportKind::Memory),
        ExternalKind::Global => Ok(ExportKind::Global),
        other => Err(format!("it exports a {other:?}")),
    }
}

/// How many values a function is given.
fn params(types: &TypesRef, function: u32) -> u32 {
    let ty = types.core_function_at(function);
    types[ty].unwrap_func().params().len() as u32
}

/// What goes in before an instruction.
#[derive(Clone, Copy)]
enum Counted {
    /// The budget gives this much, here where a function or a turn begins.
    Takes(i64),
    /// The budget gives by the length on the stack.
    Moves,
}

/// A function's body with its counting, as a code section holds it.
fn counted(wasm: &[u8], body: &FunctionBody, params: u32, budget: u32) -> Result<Vec<u8>, String> {
    // The locals as declared, and one more: the length an instruction that
    // moves memory was given.
    let mut locals = body.get_locals_reader().map_err(said)?;
    let (groups, from) = (locals.get_count(), locals.original_position());
    let mut length = params;
    for _ in 0..groups {
        length += locals.read().map_err(said)?.0;
    }
    let mut out = Vec::with_capacity(body.range().len() * 2);
    (groups + 1).encode(&mut out);
    out.extend_from_slice(&wasm[from..locals.original_position()]);
    1u32.encode(&mut out);
    ValType::I32.encode(&mut out);

    let mut puts = weighed(body)?;
    puts.sort_by_key(|&(at, _)| at);
    let mut done = body
        .get_operators_reader()
        .map_err(said)?
        .original_position();
    for (at, put) in puts {
        out.extend_from_slice(&wasm[done..at]);
        done = at;
        match put {
            Counted::Takes(weight) => take(&mut out, budget, weight),
            Counted::Moves => take_length(&mut out, budget, length),
        }
    }
    out.extend_from_slice(&wasm[done..body.range().end]);
    Ok(out)
}

/// Where a body's counting goes in the file. An instruction weighs one, in
/// the innermost loop round it or, with none, in the function; what only
/// closes a block runs nothing.
fn weighed(body: &FunctionBody) -> Result<Vec<(usize, Counted)>, String> {
    let mut reader = body.get_operators_reader().map_err(said)?;
    let mut puts = Vec::new();
    // Where each open loop's turn begins, and its weight; the function first.
    let mut turns = vec![(reader.original_position(), 0)];
    // Of each open block, whether it is a loop; the function's own is none.
    let mut blocks = vec![false];
    while !reader.eof() {
        let at = reader.original_position();
        let operator = reader.read().map_err(said)?;
        if let Operator::End = operator {
            if blocks.pop() == Some(true)
                && let Some((from, weight)) = turns.pop()
            {
                puts.push((from, Counted::Takes(weight)));
            }
            continue;
        }
        if let Operator::Else = operator {
            continue;
        }
        if let Some((_, weight)) = turns.last_mut() {
            *weight += 1;
        }
        match operator {
            Operator::Loop { .. } => {
                blocks.push(true);
                turns.push((reader.original_position(), 0));
            }
            Operator::Block { .. } | Operator::If { .. } => blocks.push(false),
            Operator::MemoryFill { .. }
            | Operator::MemoryCopy { .. }
            | Operator::MemoryInit { .. } => puts.push((at, Counted::Moves)),
            Operator::TableGrow { .. }
            | Operator::TableFill { .. }
            | Operator::TableCopy { .. }
            | Operator::TableInit { .. } => {
                return Err(format!("nobody can tell the work of {operator:?}"));
            }
            _ => {}
        }
    }
    puts.extend(
        turns
            .into_iter()
            .map(|(at, weight)| (at, Counted::Takes(weight))),
    );
    Ok(puts)
}

/// Has the budget give `weight`, and what giving it runs, and trap once it
/// is spent.
fn take(out: &mut Vec<u8>, budget: u32, weight: i64) {
    let counting = [
        Instruction::GlobalGet(budget),
        Instruction::I64Const(weight + COUNTING),
        Instruction::I64Sub,
        Instruction::GlobalSet(budget),
        Instruction::GlobalGet(budget),
        Instruction::I64Const(0),
        Instruction::I64LtS,
        Instruction::If(BlockType::Empty),
        Instruction::Unreachable,
        Instruction::End,
    ];
    put(out, &counting);
}

/// Has the budget give an eighth of the length on the stack, which stays
/// there. The next turn or entry traps if that was the last of it.
fn take_length(out: &mut Vec<u8>, budget: u32, length: u32) {
    let counting = [
        Instruction::LocalSet(length),
        Instruction::GlobalGet(budget),
        Instruction::LocalGet(length),
        Instruction::I64ExtendI32U,
        Instruction::I64Const(3),
        Instruction::I64ShrU,
        Instruction::I64Sub,
        Instruction::GlobalSet(budget),
        Instruction::LocalGet(length),
    ];
    put(out, &counting);
}

fn put(out: &mut Vec<u8>, instructions: &[Instruction]) {
    for instruction in instructions {
        instruction.encode(out);
    }
}

#[cfg(test)]
mod tests;

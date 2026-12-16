//! Reading the tensors out of a `PyTorch` checkpoint in its older format,
//! as `torch.save` wrote it before version 1.6: five pickles, then each
//! tensor's numbers.
//!
//! Python's pickles can name any function to run. This reader runs none:
//! it understands only numbers, strings, lists, tuples, dictionaries and
//! the two ways `PyTorch` describes a tensor, and anything else becomes an
//! inert value that is never used.

use std::collections::HashMap;
use std::io::{self, Read, Seek, SeekFrom};

use crate::Error;

/// How a tensor's numbers are kept in the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Float,
    Half,
}

impl Kind {
    const fn bytes(self) -> usize {
        match self {
            Self::Float => 4,
            Self::Half => 2,
        }
    }
}

/// Where a tensor's numbers are, and its shape.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Place {
    pub(crate) storage: String,
    pub(crate) kind: Kind,
    pub(crate) offset: usize,
    pub(crate) shape: Vec<usize>,
    pub(crate) stride: Vec<usize>,
}

/// A value from a pickle, as far as this reader understands it.
#[derive(Clone, Debug, PartialEq)]
enum Value {
    None,
    Bool(bool),
    Int(i64),
    Float(f64),
    Text(String),
    Tuple(Vec<Self>),
    List(Vec<Self>),
    Dict(Vec<(Self, Self)>),
    /// A function or class named by the pickle; never called.
    Name(String),
    Storage(String, Kind),
    Tensor(Place),
    /// Anything else: kept only so the stack stays in step.
    Other,
    Mark,
}

/// The tensors of a checkpoint by name, with `module.` taken off the
/// names of one saved from several graphics cards.
pub(crate) fn read_places(
    file: &mut impl Read,
) -> Result<(HashMap<String, Place>, Vec<String>), Error> {
    for _ in 0..3 {
        drop(load(file)?);
    }
    let mut places = HashMap::new();
    collect(&load(file)?, "", &mut places);
    let Value::List(keys) = load(file)? else { return Err(bad("no list of storages")) };
    let keys = keys.into_iter().map(|key| text(&key)).collect::<Result<_, _>>()?;
    Ok((places, keys))
}

/// Reads the numbers of the storages whose keys are wanted, in the order
/// the file keeps them, skipping the rest. `kinds` says how each storage's
/// numbers are kept, as the tensors using it say.
pub(crate) fn read_storages(
    file: &mut (impl Read + Seek),
    keys: &[String],
    kinds: &HashMap<String, Kind>,
    wanted: &dyn Fn(&str) -> bool,
) -> Result<HashMap<String, Vec<f32>>, Error> {
    let mut found = HashMap::new();
    for key in keys {
        let count = usize::try_from(i64::from_le_bytes(take(file)?)).map_err(|_| bad("size"))?;
        let kind = kinds.get(key).copied().unwrap_or(Kind::Float);
        let size = count.checked_mul(kind.bytes()).ok_or_else(|| bad("size"))?;
        if !wanted(key) {
            file.seek(SeekFrom::Current(i64::try_from(size).map_err(|_| bad("size"))?))?;
            continue;
        }
        let mut raw = vec![0_u8; size];
        file.read_exact(&mut raw)?;
        found.insert(key.clone(), numbers(&raw, kind));
    }
    Ok(found)
}

fn numbers(raw: &[u8], kind: Kind) -> Vec<f32> {
    match kind {
        Kind::Float => raw.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect(),
        Kind::Half => raw.as_chunks::<2>().0.iter().map(|b| half(u16::from_le_bytes(*b))).collect(),
    }
}

/// An IEEE half-precision number as a float.
fn half(bits: u16) -> f32 {
    let sign = if bits & 0x8000 == 0 { 1.0 } else { -1.0 };
    let exponent = i32::from((bits >> 10) & 0x1f);
    let fraction = f32::from(bits & 0x3ff);
    match exponent {
        0 => sign * fraction * 2.0_f32.powi(-24),
        31 if fraction == 0.0 => sign * f32::INFINITY,
        31 => f32::NAN,
        _ => sign * (1.0 + fraction / 1024.0) * 2.0_f32.powi(exponent - 15),
    }
}

/// Finds the tensors in a (possibly nested) dictionary, naming each by
/// its keys joined with dots.
fn collect(value: &Value, prefix: &str, places: &mut HashMap<String, Place>) {
    match value {
        Value::Dict(pairs) => {
            for (key, value) in pairs {
                let Value::Text(key) = key else { continue };
                let key = key.strip_prefix("module.").unwrap_or(key);
                let inner = if prefix.is_empty() || prefix == "state_dict" {
                    key.to_owned()
                } else {
                    format!("{prefix}.{key}")
                };
                collect(value, &inner, places);
            }
        }
        Value::Tensor(place) => {
            places.insert(prefix.to_owned(), place.clone());
        }
        _ => {}
    }
}

fn bad(what: &str) -> Error {
    Error(format!("the model file is not as expected ({what})"))
}

fn text(value: &Value) -> Result<String, Error> {
    match value {
        Value::Text(text) => Ok(text.clone()),
        _ => Err(bad("a name that is not text")),
    }
}

fn take<const N: usize>(file: &mut impl Read) -> io::Result<[u8; N]> {
    let mut bytes = [0; N];
    file.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn byte(file: &mut impl Read) -> io::Result<u8> {
    take::<1>(file).map(|[b]| b)
}

fn sized(file: &mut impl Read, size: usize) -> Result<Vec<u8>, Error> {
    if size > 1 << 30 {
        return Err(bad("a string too long"));
    }
    let mut bytes = vec![0; size];
    file.read_exact(&mut bytes)?;
    Ok(bytes)
}

fn utf8(bytes: Vec<u8>) -> Result<Value, Error> {
    String::from_utf8(bytes).map(Value::Text).map_err(|_| bad("text that is not UTF-8"))
}

fn line(file: &mut impl Read) -> Result<String, Error> {
    let mut bytes = Vec::new();
    loop {
        match byte(file)? {
            b'\n' => break,
            b if bytes.len() < 256 => bytes.push(b),
            _ => return Err(bad("a name too long")),
        }
    }
    String::from_utf8(bytes).map_err(|_| bad("a name that is not UTF-8"))
}

/// One pickle's machine: the stack, the marks and the memo.
#[derive(Default)]
struct Machine {
    stack: Vec<Value>,
    memo: HashMap<u32, Value>,
}

impl Machine {
    fn pop(&mut self) -> Result<Value, Error> {
        self.stack.pop().ok_or_else(|| bad("an empty stack"))
    }

    /// Everything above the last mark, which is taken off too.
    fn since_mark(&mut self) -> Result<Vec<Value>, Error> {
        let at = self.stack.iter().rposition(|v| *v == Value::Mark).ok_or_else(|| bad("mark"))?;
        let items = self.stack.split_off(at + 1);
        self.stack.pop();
        Ok(items)
    }

    fn top(&mut self) -> Result<&mut Value, Error> {
        self.stack.last_mut().ok_or_else(|| bad("an empty stack"))
    }

    fn remember(&mut self, at: u32) -> Result<(), Error> {
        let top = self.stack.last().cloned().ok_or_else(|| bad("an empty stack"))?;
        self.memo.insert(at, top);
        Ok(())
    }

    fn recall(&mut self, at: u32) -> Result<(), Error> {
        let value = self.memo.get(&at).cloned().ok_or_else(|| bad("a missing memo"))?;
        self.stack.push(value);
        Ok(())
    }

    fn tuple(&mut self, size: usize) -> Result<(), Error> {
        let at = self.stack.len().checked_sub(size).ok_or_else(|| bad("a short stack"))?;
        let items = self.stack.split_off(at);
        self.stack.push(Value::Tuple(items));
        Ok(())
    }

    /// Adds items to the dictionary or list under them: one pair, one
    /// item, or all those above the last mark.
    fn fill(&mut self, code: u8) -> Result<(), Error> {
        let items = match code {
            b's' => {
                let value = self.pop()?;
                vec![self.pop()?, value]
            }
            b'a' => vec![self.pop()?],
            _ => self.since_mark()?,
        };
        if matches!(code, b's' | b'u') { self.set_items(items) } else { self.append(items) }
    }

    /// A tuple, list or dictionary of the items.
    fn gather(&mut self, code: u8, items: Vec<Value>) -> Result<(), Error> {
        match code {
            b't' => self.stack.push(Value::Tuple(items)),
            b'l' => self.stack.push(Value::List(items)),
            _ => {
                self.stack.push(Value::Dict(Vec::new()));
                self.set_items(items)?;
            }
        }
        Ok(())
    }

    fn set_items(&mut self, items: Vec<Value>) -> Result<(), Error> {
        let Value::Dict(pairs) = self.top()? else { return Err(bad("items for no dictionary")) };
        let mut items = items.into_iter();
        while let (Some(key), Some(value)) = (items.next(), items.next()) {
            pairs.push((key, value));
        }
        Ok(())
    }

    fn append(&mut self, items: Vec<Value>) -> Result<(), Error> {
        match self.top()? {
            Value::List(list) => list.extend(items),
            Value::Other => {}
            _ => return Err(bad("items for no list")),
        }
        Ok(())
    }

    fn reduce(&mut self) -> Result<(), Error> {
        let arguments = self.pop()?;
        let called = self.pop()?;
        let made = match (&called, arguments) {
            (Value::Name(name), Value::Tuple(arguments))
                if name == "torch._utils._rebuild_tensor_v2" =>
            {
                tensor(&arguments)?
            }
            (Value::Name(name), _) if name == "collections.OrderedDict" => Value::Dict(Vec::new()),
            _ => Value::Other,
        };
        self.stack.push(made);
        Ok(())
    }

    fn persistent(&mut self) -> Result<(), Error> {
        let made = match self.pop()? {
            Value::Tuple(id) => match id.as_slice() {
                [Value::Text(what), Value::Name(kind), Value::Text(key), ..]
                    if what == "storage" =>
                {
                    Value::Storage(key.clone(), storage_kind(kind)?)
                }
                _ => Value::Other,
            },
            _ => Value::Other,
        };
        self.stack.push(made);
        Ok(())
    }
}

fn storage_kind(name: &str) -> Result<Kind, Error> {
    match name {
        "torch.FloatStorage" => Ok(Kind::Float),
        "torch.HalfStorage" => Ok(Kind::Half),
        _ => Err(bad(&format!("numbers kept as {name}"))),
    }
}

fn tensor(arguments: &[Value]) -> Result<Value, Error> {
    let [
        Value::Storage(storage, kind),
        Value::Int(offset),
        Value::Tuple(shape),
        Value::Tuple(stride),
        ..,
    ] = arguments
    else {
        return Err(bad("a tensor described oddly"));
    };
    Ok(Value::Tensor(Place {
        storage: storage.clone(),
        kind: *kind,
        offset: usize::try_from(*offset).map_err(|_| bad("a negative offset"))?,
        shape: sizes(shape)?,
        stride: sizes(stride)?,
    }))
}

fn sizes(values: &[Value]) -> Result<Vec<usize>, Error> {
    values
        .iter()
        .map(|value| match value {
            Value::Int(n) => usize::try_from(*n).map_err(|_| bad("a negative size")),
            _ => Err(bad("a size that is not a number")),
        })
        .collect()
}

/// Runs one pickle to its end and gives back what it built.
fn load(file: &mut impl Read) -> Result<Value, Error> {
    let mut machine = Machine::default();
    loop {
        let code = byte(file)?;
        if code == b'.' {
            return machine.pop();
        }
        if let Some(value) = constant(code).map_or_else(|| scalar(code, file), |v| Ok(Some(v)))? {
            machine.stack.push(value);
        } else {
            structure(&mut machine, code, file)?;
        }
    }
}

const fn constant(code: u8) -> Option<Value> {
    Some(match code {
        b'(' => Value::Mark,
        b'N' => Value::None,
        0x88 => Value::Bool(true),
        0x89 => Value::Bool(false),
        b'}' => Value::Dict(Vec::new()),
        b']' => Value::List(Vec::new()),
        b')' => Value::Tuple(Vec::new()),
        _ => return None,
    })
}

/// A number, some text or a name read from the file, if the code is one.
fn scalar(code: u8, file: &mut impl Read) -> Result<Option<Value>, Error> {
    let value = match code {
        b'K' | b'M' | b'J' | 0x8a => integer(code, file)?,
        b'G' => Value::Float(f64::from_be_bytes(take(file)?)),
        b'X' | b'T' | 0x8c | b'U' => string(code, file)?,
        b'c' => Value::Name(format!("{}.{}", line(file)?, line(file)?)),
        _ => return Ok(None),
    };
    Ok(Some(value))
}

/// A whole number of one, two or four bytes, or of as many as it says.
fn integer(code: u8, file: &mut impl Read) -> Result<Value, Error> {
    Ok(match code {
        b'K' => Value::Int(i64::from(byte(file)?)),
        b'M' => Value::Int(i64::from(u16::from_le_bytes(take(file)?))),
        b'J' => Value::Int(i64::from(i32::from_le_bytes(take(file)?))),
        _ => long(file)?,
    })
}

/// Text whose length is given in four bytes or in one.
fn string(code: u8, file: &mut impl Read) -> Result<Value, Error> {
    let size = match code {
        b'X' | b'T' => usize::try_from(u32::from_le_bytes(take(file)?)).map_err(|_| bad("size"))?,
        _ => usize::from(byte(file)?),
    };
    utf8(sized(file, size)?)
}

fn long(file: &mut impl Read) -> Result<Value, Error> {
    let size = usize::from(byte(file)?);
    let bytes = sized(file, size)?;
    if size > 8 {
        return Ok(Value::Other);
    }
    let negative = bytes.last().is_some_and(|b| b & 0x80 != 0);
    let mut full = [if negative { 0xff } else { 0 }; 8];
    full.iter_mut().zip(&bytes).for_each(|(slot, byte)| *slot = *byte);
    Ok(Value::Int(i64::from_le_bytes(full)))
}

/// Tuples, lists and dictionaries, and filling them.
fn structure(machine: &mut Machine, code: u8, file: &mut impl Read) -> Result<(), Error> {
    match code {
        b't' | b'l' | b'd' => {
            let items = machine.since_mark()?;
            machine.gather(code, items)?;
        }
        0x85..=0x87 => machine.tuple(usize::from(code - 0x84))?,
        b's' | b'u' | b'a' | b'e' => machine.fill(code)?,
        _ => return calls(machine, code, file),
    }
    Ok(())
}

fn calls(machine: &mut Machine, code: u8, file: &mut impl Read) -> Result<(), Error> {
    match code {
        0x80 => drop(byte(file)?),
        b'R' => machine.reduce()?,
        b'Q' => machine.persistent()?,
        // WHY: setting an object's state keeps the object as it is
        b'b' | b'0' | 0x81 => discard(machine, code)?,
        _ => return memo(machine, code, file),
    }
    Ok(())
}

fn memo(machine: &mut Machine, code: u8, file: &mut impl Read) -> Result<(), Error> {
    match code {
        b'q' | b'r' | 0x94 => remember(machine, code, file),
        b'h' => machine.recall(u32::from(byte(file)?)),
        b'j' => machine.recall(u32::from_le_bytes(take(file)?)),
        _ => Err(bad(&format!("pickle code {code:#04x}"))),
    }
}

/// Keeps the top of the stack under the place given in one byte or four,
/// or under the next free place.
fn remember(machine: &mut Machine, code: u8, file: &mut impl Read) -> Result<(), Error> {
    let at = match code {
        b'q' => u32::from(byte(file)?),
        b'r' => u32::from_le_bytes(take(file)?),
        _ => u32::try_from(machine.memo.len()).map_err(|_| bad("memo"))?,
    };
    machine.remember(at)
}

/// Drops what setting a state or popping takes; making a new object leaves
/// a stand-in for it.
fn discard(machine: &mut Machine, code: u8) -> Result<(), Error> {
    drop(machine.pop()?);
    if code == 0x81 {
        drop(machine.pop()?);
        machine.stack.push(Value::Other);
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests;

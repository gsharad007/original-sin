use std::io::Cursor;

use super::*;

/// Writes pickle instructions by hand.
#[derive(Default)]
struct Pickle(Vec<u8>);

impl Pickle {
    fn op(mut self, bytes: &[u8]) -> Self {
        self.0.extend_from_slice(bytes);
        self
    }

    fn text(self, text: &str) -> Self {
        let size = u32::try_from(text.len()).expect("short").to_le_bytes();
        self.op(b"X").op(&size).op(text.as_bytes())
    }

    fn name(self, module: &str, name: &str) -> Self {
        self.op(format!("c{module}\n{name}\n").as_bytes())
    }

    fn small(self, n: u8) -> Self {
        self.op(&[b'K', n])
    }

    fn ordered_dict(self) -> Self {
        self.name("collections", "OrderedDict").op(b")R")
    }

    fn tensor(self, storage: &str, kind: &str, offset: u8, shape: &[u8]) -> Self {
        let mut pickle = self.name("torch._utils", "_rebuild_tensor_v2").op(b"(");
        pickle = pickle.op(b"(").text("storage").name("torch", kind).text(storage);
        pickle = pickle.text("cpu").small(6).op(b"N").op(b"tQ").small(offset);
        pickle = shape.iter().fold(pickle.op(b"("), |p, n| p.small(*n)).op(b"t");
        let mut stride = vec![1_u8; shape.len()];
        for at in (0..shape.len().saturating_sub(1)).rev() {
            stride[at] = stride[at + 1] * shape[at + 1];
        }
        pickle = stride.iter().fold(pickle.op(b"("), |p, n| p.small(*n)).op(b"t");
        pickle.op(&[0x89]).ordered_dict().op(b"tR")
    }

    fn end(self) -> Vec<u8> {
        self.op(b".").0
    }
}

fn checkpoint() -> Vec<u8> {
    checkpoint_from(0)
}

/// A checkpoint as `torch.save` wrote it before 1.6: three pickles about
/// the file, the checkpoint, the storage keys, then each storage. Its
/// tensor `a` starts `start` numbers into its storage.
pub(crate) fn checkpoint_from(start: u8) -> Vec<u8> {
    let magic = Pickle::default().op(&[0x80, 2, 0x8a, 2, 0x6a, 0xa8]).end();
    let version = Pickle::default().op(&[0x80, 2, b'M', 0xe9, 3]).end();
    let info = Pickle::default().op(b"}").text("little_endian").op(&[0x88]).op(b"s").end();
    let mut state = Pickle::default().op(&[0x80, 2]).op(b"}q\x00(").text("epoch").small(3);
    state = state.text("state_dict").ordered_dict().op(b"(");
    state = state.text("module.a").tensor("0", "FloatStorage", start, &[2, 3]);
    state = state.text("module.b").tensor("1", "HalfStorage", 1, &[2]);
    state = state.text("module.c").tensor("2", "FloatStorage", 0, &[1]);
    let state = state.op(b"u").op(b"u").end();
    let keys = Pickle::default().op(b"](").text("0").text("1").text("2").op(b"e").end();
    let mut file = [magic, version, info, state, keys].concat();
    let floats: Vec<u8> = (0_u8..6).flat_map(|n| f32::from(n).to_le_bytes()).collect();
    file.extend(6_i64.to_le_bytes().iter().chain(&floats));
    let halves: [u16; 3] = [0x3c00, 0xc000, 0x3800];
    file.extend(3_i64.to_le_bytes().iter().chain(&halves.map(u16::to_le_bytes).concat()));
    file.extend(1_i64.to_le_bytes().iter().chain(&9.5_f32.to_le_bytes()));
    file
}

#[test]
fn the_tensors_of_an_old_checkpoint_are_found_by_name() {
    let mut file = Cursor::new(checkpoint());
    let (places, keys) = read_places(&mut file).expect("places");
    assert_eq!(keys, ["0", "1", "2"]);
    let a = &places["a"];
    assert_eq!(
        (a.storage.as_str(), a.kind, a.shape.as_slice(), a.stride.as_slice()),
        ("0", Kind::Float, &[2, 3][..], &[3, 1][..])
    );
    assert_eq!((places["b"].kind, places["b"].offset), (Kind::Half, 1));
    let kinds = places.values().map(|p| (p.storage.clone(), p.kind)).collect();
    let numbers = read_storages(&mut file, &keys, &kinds, &|key| key != "0").expect("numbers");
    assert_eq!(numbers["1"], [1.0, -2.0, 0.5]);
    assert_eq!(numbers["2"], [9.5], "a skipped storage leaves the next in step");
    assert!(!numbers.contains_key("0"));
}

#[test]
fn half_precision_numbers_are_read_exactly() {
    assert_eq!(half(0x3c00), 1.0);
    assert_eq!(half(0xc000), -2.0);
    assert_eq!(half(0x0001), 2.0_f32.powi(-24));
    assert_eq!(half(0x7c00), f32::INFINITY);
    assert!(half(0x7e00).is_nan());
}

fn run(pickle: Vec<u8>) -> Result<Value, Error> {
    load(&mut Cursor::new(pickle))
}

/// One of each value the reader knows, a call to a function it must not
/// run, and an object it does not know, all in a tuple.
fn every_kind() -> Vec<u8> {
    let mut pickle = Pickle::default().op(&[0x80, 4]).op(b"(");
    pickle = pickle.op(b"N").op(&[0x88, 0x89]).op(&[b'J', 0xff, 0xff, 0xff, 0xff]);
    pickle = pickle.op(&[0x8a, 1, 0xff]).op(b"G").op(&2.5_f64.to_be_bytes());
    pickle = pickle.op(&[0x8c, 2]).op(b"hi").op(&[b'U', 1, b'u']).op(b"T\x01\x00\x00\x00t");
    pickle = pickle.op(&[b'r', 9, 0, 0, 0, 0x94, b'0']).op(&[b'j', 9, 0, 0, 0]);
    pickle = pickle.op(b"(K\x01K\x02d").op(b"K\x07").op(&[0x85]).op(b"K\x01K\x02K\x03").op(&[0x87]);
    pickle = pickle.name("os", "system").text("rm -rf /").op(&[0x85]).op(b"R");
    pickle = pickle.name("builtins", "object").op(b")").op(&[0x81]).op(b"}b");
    pickle = pickle.op(b"(K\x05l").op(b"K\x06a").op(&[0x8a, 9]).op(&[0; 9]).op(b"t");
    pickle.end()
}

#[test]
fn every_kind_of_value_is_read_and_nothing_is_called() {
    let Value::Tuple(values) = run(every_kind()).expect("read") else { panic!("a tuple") };
    let expected = [
        Value::None,
        Value::Bool(true),
        Value::Bool(false),
        Value::Int(-1),
        Value::Int(-1),
        Value::Float(2.5),
        Value::Text("hi".into()),
        Value::Text("u".into()),
        // Remembered, taken off, then recalled.
        Value::Text("t".into()),
        Value::Dict(vec![(Value::Int(1), Value::Int(2))]),
        Value::Tuple(vec![Value::Int(7)]),
        Value::Tuple(vec![Value::Int(1), Value::Int(2), Value::Int(3)]),
        Value::Other,
        Value::Other,
        Value::List(vec![Value::Int(5), Value::Int(6)]),
        Value::Other,
    ];
    assert_eq!(values, expected);
}

#[test]
fn broken_pickles_are_refused() {
    let refused = |bytes: &[u8]| run(bytes.to_vec()).is_err();
    assert!(refused(b"."), "nothing on the stack");
    assert!(refused(b"t."), "no mark");
    assert!(refused(b"\xff"), "an unknown code");
    assert!(refused(b"h\x01."), "nothing remembered");
    assert!(refused(b"K\x01K\x02s."), "items for no dictionary");
    assert!(refused(b"K\x01a."), "items for no list");
    assert!(refused(b"X\x02\x00\x00\x00\xff\xfe."), "not UTF-8");
    assert!(refused(b"X\xff\xff\xff\x7f"), "a string too long");
    assert!(refused(&[0x86, b'.']), "a short stack");
    let int_storage = Pickle::default().op(b"(").text("storage").name("torch", "IntStorage");
    assert!(run(int_storage.text("0").op(b"tQ").end()).is_err(), "integers are not weights");
    let odd = Pickle::default().name("torch._utils", "_rebuild_tensor_v2").op(b"(K\x01tR");
    assert!(run(odd.end()).is_err(), "a tensor without a storage");
    assert!(read_places(&mut Cursor::new(b"K\x01.K\x01.K\x01.}.K\x01.".to_vec())).is_err());
}

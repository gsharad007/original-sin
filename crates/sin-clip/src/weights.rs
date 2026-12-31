//! The model's numbers, read from the checkpoint by name.

use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use ndarray::{Array1, Array2, ArrayD, IxDyn};

use crate::Error;
use crate::pickle::{Place, read_places, read_storages};

/// The tensors whose names were asked for, ready to be taken one by one.
pub(crate) struct Weights {
    tensors: HashMap<String, ArrayD<f32>>,
}

impl Weights {
    /// Reads the tensors whose names `wanted` accepts, leaving the rest of
    /// the file unread.
    pub(crate) fn read(path: &Path, wanted: &dyn Fn(&str) -> bool) -> Result<Self, Error> {
        let mut file = BufReader::new(File::open(path)?);
        let (places, keys) = read_places(&mut file)?;
        let places: HashMap<String, Place> =
            places.into_iter().filter(|(name, _)| wanted(name)).collect();
        let kinds = places.values().map(|place| (place.storage.clone(), place.kind)).collect();
        let needed: std::collections::HashSet<&str> =
            places.values().map(|place| place.storage.as_str()).collect();
        let storages = read_storages(&mut file, &keys, &kinds, &|key| needed.contains(key))?;
        let tensors = places
            .into_iter()
            .map(|(name, place)| {
                let numbers = storages.get(&place.storage).ok_or_else(|| missing(&name))?;
                Ok((name, gather(numbers, &place).ok_or_else(|| missing(&place.storage))?))
            })
            .collect::<Result<_, Error>>()?;
        Ok(Self { tensors })
    }

    pub(crate) fn has(&self, name: &str) -> bool {
        self.tensors.contains_key(name)
    }

    fn take(&mut self, name: &str) -> Result<ArrayD<f32>, Error> {
        self.tensors.remove(name).ok_or_else(|| missing(name))
    }

    pub(crate) fn matrix(&mut self, name: &str) -> Result<Array2<f32>, Error> {
        self.take(name)?.into_dimensionality().map_err(|_| shape(name))
    }

    pub(crate) fn vector(&mut self, name: &str) -> Result<Array1<f32>, Error> {
        self.take(name)?.into_dimensionality().map_err(|_| shape(name))
    }

    /// A tensor of any shape, flattened to rows of its first axis.
    pub(crate) fn rows(&mut self, name: &str) -> Result<Array2<f32>, Error> {
        let tensor = self.take(name)?;
        let rows = tensor.shape().first().copied().ok_or_else(|| shape(name))?;
        let width = tensor.len() / rows.max(1);
        tensor.into_shape_with_order((rows, width)).map_err(|_| shape(name))
    }
}

/// The tensor's numbers in row-major order, wherever its strides put them.
fn gather(numbers: &[f32], place: &Place) -> Option<ArrayD<f32>> {
    let count: usize = place.shape.iter().product();
    if is_in_order(place) {
        let kept = numbers.get(place.offset..)?.get(..count)?.to_vec();
        return ArrayD::from_shape_vec(IxDyn(&place.shape), kept).ok();
    }
    let mut out = Vec::with_capacity(count);
    let mut index = vec![0_usize; place.shape.len()];
    for _ in 0..count {
        let at = place.offset
            + index.iter().zip(&place.stride).map(|(i, stride)| i * stride).sum::<usize>();
        out.push(*numbers.get(at)?);
        for (at, size) in index.iter_mut().zip(&place.shape).rev() {
            *at += 1;
            if *at < *size {
                break;
            }
            *at = 0;
        }
    }
    ArrayD::from_shape_vec(IxDyn(&place.shape), out).ok()
}

/// Whether the numbers lie one after another as they are read.
fn is_in_order(place: &Place) -> bool {
    let mut step = 1;
    place.shape.iter().zip(&place.stride).rev().all(|(size, stride)| {
        let is_next = *stride == step;
        step *= size;
        is_next
    })
}

fn missing(name: &str) -> Error {
    Error(format!("the model file has no {name}"))
}

fn shape(name: &str) -> Error {
    Error(format!("the model file's {name} has an unexpected shape"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pickle::Kind;

    fn place(offset: usize, shape: &[usize], stride: &[usize]) -> Place {
        let (shape, stride) = (shape.to_vec(), stride.to_vec());
        Place { storage: "0".into(), kind: Kind::Float, offset, shape, stride }
    }

    #[test]
    fn only_tensors_kept_as_they_are_read_are_copied_whole() {
        assert!(is_in_order(&place(7, &[4, 2, 3], &[6, 3, 1])));
        assert!(!is_in_order(&place(0, &[3, 2], &[1, 3])), "turned");
        assert!(!is_in_order(&place(0, &[2, 3], &[4, 1])), "part of a wider one");
    }

    #[test]
    fn strided_tensors_are_gathered_in_order() {
        let numbers: Vec<f32> = (0_u8..6).map(f32::from).collect();
        let plain = gather(&numbers, &place(0, &[2, 3], &[3, 1])).expect("plain");
        assert_eq!(plain.iter().copied().collect::<Vec<_>>(), [0.0, 1.0, 2.0, 3.0, 4.0, 5.0]);
        let turned = gather(&numbers, &place(0, &[3, 2], &[1, 3])).expect("turned");
        assert_eq!(turned.iter().copied().collect::<Vec<_>>(), [0.0, 3.0, 1.0, 4.0, 2.0, 5.0]);
        assert!(gather(&numbers, &place(4, &[2, 3], &[3, 1])).is_none(), "past the end");
    }

    fn written(start: u8) -> tempfile::TempPath {
        let file = tempfile::NamedTempFile::new().expect("file");
        std::fs::write(file.path(), crate::pickle::tests::checkpoint_from(start)).expect("written");
        file.into_temp_path()
    }

    fn message<T>(result: Result<T, Error>) -> Option<String> {
        result.err().map(|error| error.to_string())
    }

    #[test]
    fn tensors_are_taken_once_in_the_shape_asked_for() {
        let path = written(0);
        let mut weights = Weights::read(&path, &|name| name != "c").expect("weights");
        assert!(weights.has("a") && !weights.has("c"), "only what was wanted");
        assert_eq!(weights.matrix("a").expect("a").dim(), (2, 3));
        assert_eq!(message(weights.vector("a")).as_deref(), Some("the model file has no a"));
        assert_eq!(weights.rows("b").expect("b").dim(), (2, 1));
        let mut all = Weights::read(&path, &|_| true).expect("all");
        let wrong = message(all.matrix("c"));
        assert_eq!(wrong.as_deref(), Some("the model file's c has an unexpected shape"));
    }

    #[test]
    fn a_tensor_past_its_numbers_is_refused() {
        let found = message(Weights::read(&written(4), &|_| true).map(|_| ()));
        assert_eq!(found.as_deref(), Some("the model file has no 0"));
    }
}
